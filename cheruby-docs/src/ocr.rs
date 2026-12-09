//! Reading scans and images on the remote server (F-M-6). Pages are drawn
//! locally, sent as JPEG to a vision model behind an OpenAI-compatible server on
//! loopback (an AI gateway), and what it reads is kept in <user>.ocr.sqlite by the
//! file's sha256 and page. That file is not the index: a Rebuild or a new
//! embedding model never sends a page again.
//!
//!     DOCS_REMOTE_URL   the server, as for remote embedding
//!     DOCS_OCR_MODEL    the vision model there, as that server names it
//!     DOCS_OCR_KEY      a key of that server allowed that model only

use std::{
    io::Cursor,
    path::Path,
    time::{Duration, Instant},
};

use base64::Engine as _;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};

/// Longest side of a page sent, in pixels: body text on A4 stays legible.
pub const SIDE: u32 = 1600;
/// Pages read in one pass; the rest wait for the next.
pub const MAX_PAGES: usize = 300;
/// Pages of one PDF ever read: past it, a long scan stays partly unread.
pub const MAX_FILE_PAGES: i64 = 100;
/// The remote server may take about two minutes to wake its GPU machine, and
/// answers 5xx meanwhile.
const RETRY_EVERY: Duration = Duration::from_secs(10);
const RETRY_FOR: Duration = Duration::from_secs(180);
const TIMEOUT: Duration = Duration::from_secs(300);
/// About twice a dense page: a model repeating itself stops there, its page
/// failed, instead of running into TIMEOUT.
const MAX_TOKENS: u32 = 4096;
/// The model server's own option, which LiteLLM passes on: 1.15 read every looping page
/// tried on 2026-12-04.
const REPEAT_PENALTY: f64 = 1.15;
/// The two ways a model looping on a page ends; read_page tries such a page again.
const CUT: &str = "the answer was cut at the model's length limit.";
const REPEATING: &str = "the model kept repeating itself on this page.";
/// Refused before decoding: far above a page or a phone's photo.
const MAX_IMAGE_SIDE: u32 = 20_000;
const MAX_DECODE_BYTES: u64 = 256 << 20;
/// The pass stops this long after the run started, within the index unit's
/// TimeoutStartSec=6h: a run cut there fails and pings healthchecks.io.
pub const RUN_UNTIL: Duration = Duration::from_secs(5 * 3600);

const PROMPT: &str = "Transcribe all the text in this image, in reading order, as Markdown. \
Keep its language. Write only that text, with no comment. If there is no text, answer with nothing.";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS pages (
    sha256 TEXT NOT NULL, page INTEGER NOT NULL, text TEXT, model TEXT, read_at TEXT, error TEXT,
    PRIMARY KEY (sha256, page));";

/// What the vision model read, by file content and page (0 for an image).
/// A page that failed is tried again only with another model, so one bad
/// page does not wake the remote server every day.
pub struct Cache {
    db: Connection,
}

impl Cache {
    pub fn open(path: &Path) -> rusqlite::Result<Cache> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(10))?;
        db.execute_batch(SCHEMA)?;
        // Once: pages failed on a loop before read_page tried them again (B-M-33)
        // are read again by the same model.
        if db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 0 {
            db.execute(
                "DELETE FROM pages WHERE error IN (?, ?)",
                params![CUT, REPEATING],
            )?;
            db.execute_batch("PRAGMA user_version = 1")?;
        }
        Ok(Cache { db })
    }

    /// The text read of a page, empty when it holds none; None when it was
    /// not read, or failed.
    pub fn text(&self, sha256: &str, page: i64) -> Option<String> {
        self.db
            .query_row(
                "SELECT text FROM pages WHERE sha256 = ? AND page = ? AND error IS NULL",
                params![sha256, page],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
    }

    /// Whether model should read the page: never tried, or failed with another model.
    pub fn pending(&self, sha256: &str, page: i64, model: &str) -> bool {
        let tried: Option<(Option<String>, Option<String>)> = self
            .db
            .query_row(
                "SELECT model, error FROM pages WHERE sha256 = ? AND page = ?",
                params![sha256, page],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap_or(None);
        match tried {
            None => true,
            Some((by, Some(_))) => by.as_deref() != Some(model),
            Some((_, None)) => false,
        }
    }

    /// Kept: the text read, or why the page failed.
    pub fn keep(
        &self,
        sha256: &str,
        page: i64,
        model: &str,
        read: &Result<String, String>,
    ) -> rusqlite::Result<()> {
        let (text, error) = match read {
            Ok(t) => (Some(t.as_str()), None),
            Err(e) => (None, Some(e.as_str())),
        };
        let at = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
        self.db.execute(
            "INSERT OR REPLACE INTO pages VALUES (?, ?, ?, ?, ?, ?)",
            params![sha256, page, text, model, at, error],
        )?;
        Ok(())
    }
}

/// A picture as a JPEG within SIDE × SIDE, transparency on white.
pub fn jpeg(picture: DynamicImage) -> Result<Vec<u8>, String> {
    let picture = if picture.width() > SIDE || picture.height() > SIDE {
        picture.thumbnail(SIDE, SIDE)
    } else {
        picture
    };
    let rgba = picture.to_rgba8();
    let rgb = RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let on_white =
            |c: u8| ((u32::from(c) * u32::from(a) + 255 * (255 - u32::from(a))) / 255) as u8;
        Rgb([on_white(r), on_white(g), on_white(b)])
    });
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&rgb)
        .map_err(|e| format!("the picture cannot be made a JPEG: {e}"))?;
    Ok(out)
}

/// An image file's bytes as a picture, upright by its EXIF. Its size is judged
/// from its header, so a small file that unpacks into gigabytes is refused unread.
pub fn image_picture(data: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);
    let unreadable = |e: image::ImageError| format!("the image cannot be read: {e}");
    // A phone's photo is stored sideways, with its turn in its EXIF.
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let turn = decoder.orientation().map_err(unreadable)?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    picture.apply_orientation(turn);
    Ok(picture)
}

/// Why a page was not read: this page only, the model looping on this page
/// (read_page tries it again), or the pass stops and every page waits for
/// the next one.
#[derive(Debug, PartialEq)]
pub enum Failure {
    Page(String),
    Loop(String),
    Stop(String),
}

/// The vision model on the remote server.
pub struct Reader {
    url: String,
    pub model: String,
    key: String,
    /// After a loop, also read the page turned a quarter each way (the page's `ocr_turn`).
    turn: bool,
    http: reqwest::blocking::Client,
}

impl Reader {
    pub fn new(url: &str, model: &str, key: &str, turn: bool) -> Reader {
        Reader {
            url: format!("{}/v1/chat/completions", url.trim_end_matches('/')),
            model: model.into(),
            key: key.into(),
            turn,
            http: reqwest::blocking::Client::builder()
                .timeout(TIMEOUT)
                .no_proxy()
                .build()
                .expect("an HTTP client"),
        }
    }

    /// The text of one page. When the model loops on it, the page is read
    /// again upright with a repeat penalty and, with `turn`, a quarter turned
    /// each way; the longest answer that ends is kept. A grid of the same
    /// word or a line of `=` loops at temperature 0 and reads whole with the
    /// penalty; a page photographed sideways loops and reads whole turned,
    /// but with the penalty the model makes up dates and places. The model
    /// cannot say which way is up, and turned the wrong way it may end with
    /// made-up text, shorter than the page's (measured on 2026-12-04, B-M-33).
    /// The penalty is never the first try: it makes the model swap in
    /// synonyms for words handwriting repeats.
    pub fn read_page(&self, picture: &DynamicImage) -> Result<String, Failure> {
        let send = |p: DynamicImage, extra: Value| {
            jpeg(p)
                .map_err(Failure::Page)
                .and_then(|j| self.read(&j, extra))
        };
        let looped = match send(picture.clone(), json!({})) {
            Err(Failure::Loop(why)) => why,
            answer => return answer,
        };
        let mut tries = vec![(picture.clone(), json!({"repeat_penalty": REPEAT_PENALTY}))];
        if self.turn {
            tries.push((picture.rotate90(), json!({})));
            tries.push((picture.rotate270(), json!({})));
        }
        let mut best: Option<String> = None;
        for (p, extra) in tries {
            match send(p, extra) {
                Ok(text)
                    if best
                        .as_ref()
                        .is_none_or(|b| text.chars().count() > b.chars().count()) =>
                {
                    best = Some(text)
                }
                Err(Failure::Stop(why)) => return Err(Failure::Stop(why)),
                _ => {}
            }
        }
        best.ok_or_else(|| {
            let how = if self.turn { ", and turned" } else { "" };
            Failure::Page(format!(
                "{looped} So it did again with a repeat penalty{how}."
            ))
        })
    }

    /// The text of one JPEG, retried while the remote server wakes. `extra` joins
    /// the request's fields.
    fn read(&self, jpeg: &[u8], extra: Value) -> Result<String, Failure> {
        let picture = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let mut body = json!({
            "model": self.model,
            "temperature": 0,
            "max_tokens": MAX_TOKENS,
            "messages": [{"role": "user", "content": [
                {"type": "text", "text": PROMPT},
                {"type": "image_url", "image_url": {"url": format!("data:image/jpeg;base64,{picture}")}},
            ]}],
        });
        if let (Some(body), Value::Object(extra)) = (body.as_object_mut(), extra) {
            body.extend(extra);
        }
        let until = Instant::now() + RETRY_FOR;
        loop {
            let sent = self
                .http
                .post(&self.url)
                .bearer_auth(&self.key)
                .json(&body)
                .send();
            // The body of a refusal is not repeated: a gateway's may quote the key.
            let again = match sent {
                Ok(resp) if resp.status().is_success() => {
                    let answer: Value = resp.json().unwrap_or(Value::Null);
                    let choice = &answer["choices"][0];
                    // Cut short, an answer would be kept as the page's whole text.
                    if choice["finish_reason"] == "length" {
                        return Err(Failure::Loop(CUT.into()));
                    }
                    return match choice["message"]["content"].as_str() {
                        Some(text)
                            if text.trim_start().starts_with("<think>")
                                && !text.contains("</think>") =>
                        {
                            Err(Failure::Page(
                                "the model's answer ended while thinking.".into(),
                            ))
                        }
                        Some(text) => Ok(without_thinking(text)),
                        None => Err(Failure::Page("the model gave no text.".into())),
                    };
                }
                Ok(resp) => match resp.status().as_u16() {
                    // The model server stops a model repeating itself with a 500: this
                    // page's fault, not the remote server waking. Only the body says which.
                    500 if resp.text().is_ok_and(|t| t.contains("repeat limit")) => {
                        return Err(Failure::Loop(REPEATING.into()));
                    }
                    code @ (401 | 403) => {
                        return Err(Failure::Stop(format!(
                            "the remote server answered {code}: it refused the key, or the key \
                             is not allowed the model {}; check both in the config panel.",
                            crate::folders::py_repr(&self.model)
                        )));
                    }
                    code @ (400 | 413 | 422) => {
                        return Err(Failure::Page(format!(
                            "the remote server answered {code} to this page."
                        )));
                    }
                    code @ (500 | 502..=504) => format!("the remote server answered {code}."),
                    code => {
                        return Err(Failure::Stop(format!("the remote server answered {code}.")));
                    }
                },
                Err(e) if e.is_connect() => "the remote server cannot be reached.".to_string(),
                Err(e) if e.is_timeout() => {
                    return Err(Failure::Page(format!(
                        "no answer within {} s.",
                        TIMEOUT.as_secs()
                    )));
                }
                Err(_) => return Err(Failure::Stop("the remote server did not answer.".into())),
            };
            if Instant::now() + RETRY_EVERY > until {
                return Err(Failure::Stop(format!(
                    "{} The remote server did not answer for {} minutes.",
                    again,
                    RETRY_FOR.as_secs() / 60
                )));
            }
            std::thread::sleep(RETRY_EVERY);
        }
    }
}

/// A model that thinks aloud puts it first, between <think> tags.
fn without_thinking(text: &str) -> String {
    let text = match text.find("</think>") {
        Some(end) if text.trim_start().starts_with("<think>") => &text[end + "</think>".len()..],
        _ => text,
    };
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_page_waits_for_another_model() {
        let dir = std::env::temp_dir().join(format!("ocr-cache-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = Cache::open(&dir.join("alice.ocr.sqlite")).unwrap();
        assert!(cache.pending("abc", 1, "qwen3-vl"));
        cache
            .keep("abc", 1, "qwen3-vl", &Ok("Loyer".into()))
            .unwrap();
        cache
            .keep("abc", 2, "qwen3-vl", &Err("400".into()))
            .unwrap();
        cache
            .keep("abc", 3, "qwen3-vl", &Ok(String::new()))
            .unwrap();
        assert_eq!(cache.text("abc", 1).as_deref(), Some("Loyer"));
        assert_eq!(cache.text("abc", 2), None);
        assert_eq!(cache.text("abc", 3).as_deref(), Some(""));
        assert!(!cache.pending("abc", 1, "other"));
        assert!(!cache.pending("abc", 2, "qwen3-vl"));
        assert!(cache.pending("abc", 2, "other"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pages_failed_on_a_loop_are_read_again_once() {
        let dir = std::env::temp_dir().join(format!("ocr-loops-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("alice.ocr.sqlite");
        let old = Connection::open(&path).unwrap();
        old.execute_batch(SCHEMA).unwrap();
        for (page, error) in [(1, CUT), (2, REPEATING), (3, "no answer within 300 s.")] {
            old.execute(
                "INSERT INTO pages VALUES ('abc', ?, NULL, 'qwen3-vl', '2026-11-29 22:01', ?)",
                params![page, error],
            )
            .unwrap();
        }
        drop(old);
        let cache = Cache::open(&path).unwrap();
        assert!(cache.pending("abc", 1, "qwen3-vl"));
        assert!(cache.pending("abc", 2, "qwen3-vl"));
        assert!(!cache.pending("abc", 3, "qwen3-vl"));
        cache.keep("abc", 1, "qwen3-vl", &Err(CUT.into())).unwrap();
        drop(cache);
        assert!(!Cache::open(&path).unwrap().pending("abc", 1, "qwen3-vl"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn pictures_are_sent_small_and_bombs_refused() {
        let big = DynamicImage::new_rgba8(4000, 1000);
        let sent = image::load_from_memory(&jpeg(big).unwrap()).unwrap();
        assert_eq!((sent.width(), sent.height()), (SIDE, SIDE / 4));
        // A PNG header claiming 100000 × 100000 pixels.
        let mut png = Vec::new();
        DynamicImage::new_luma8(1, 1)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png[16..20].copy_from_slice(&100_000u32.to_be_bytes());
        png[20..24].copy_from_slice(&100_000u32.to_be_bytes());
        assert!(image_picture(&png).is_err());
    }

    #[test]
    fn thinking_is_left_out() {
        assert_eq!(without_thinking("<think>hmm</think>\n# Bail"), "# Bail");
        assert_eq!(without_thinking("  Loyer 3 %\n"), "Loyer 3 %");
    }
}
