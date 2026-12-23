//! The tools: list, find, read and search one user's folders, and write in
//! those marked writable. Shared by the MCP server and the shell commands.
//!
//! Paths in and out of the tools start with a folder's label, never with a
//! real path. A path is refused if it climbs out of its folder, follows a
//! link out of it, or names a hidden file (Syncthing's .stfolder,
//! .stversions); one the folder's filters leave out is not found. Only
//! write_file, create_folder and move_file change anything, and only in the
//! folders the folders file marks writable: they create a folder, create or
//! replace a text file, or move a file or folder within its folder, never
//! delete anything, never through a link.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, RwLock},
};

use chrono::{Local, TimeZone};
use rusqlite::{functions::FunctionFlags, types::Value as Sql};
use serde_json::Value;
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

use crate::{
    calendar, embed,
    folders::{
        Error, Item, Source, TEXT_SUFFIXES, Tree, UserFolders, hidden, image_format, kept, py_repr,
        suffix,
    },
    index,
    nextcloud::Nextcloud,
    settings::Settings,
    speech,
    text::{DOCUMENT_SUFFIXES, PyTrim, document_text, pdf_pages, py_split},
};

const MAX_LIST: usize = 300;
const MAX_FOUND: usize = 50;
const MAX_CHARS: usize = 20_000;
const MAX_PDF_PAGES: usize = 20;
const MAX_IMAGE_BYTES: u64 = 4_000_000;
pub const MAX_FETCH_BYTES: u64 = 64_000_000;
const MAX_RESULTS: usize = 10;
const MAX_WRITE_BYTES: usize = 2_000_000;
/// What transcribe_file shows of a transcript it saved to a file.
const SAVED_PREVIEW: usize = 1500;
const RRF_K: f64 = 60.0;
/// Measured on the Pi (F-M-12): the 30 best of the fusion, each by its start,
/// put the expected file in the top 5 for every test query in about 4 s. A
/// passage starts with its file name and headings (passages::passages); the
/// reranker also gets the file's folders before it (F-M-41), which put more
/// files first. Given to the embedding as well, they did not help.
const RERANK_CANDIDATES: usize = 30;
const RERANK_CHARS: usize = 360;
/// Weight of the merged order beside the reranker's (F-M-38). The reranker
/// alone dropped files that meaning ranked first; on the 88 test queries 0.75
/// put 85 in the top 5 against 81, 70 first against 67. At 1 or more, files
/// the reranker rightly lifted fell back.
const RERANK_KEEP: f64 = 0.75;
const MAX_RUN_FILES: usize = 50;
/// Requests waiting for the index unit; past this, run_index says so.
const MAX_REQUESTS: usize = 20;
/// How long run_index and transcribe_file wait before saying how far it is:
/// well under the 60 s some MCP clients give a call (B-M-6).
const RUN_WAIT_S: u64 = 25;
/// A request older than this means the index unit takes none.
const STALE_REQUEST_S: u64 = 300;
/// Between two runs of everything an agent asks for.
const FULL_RUN_GAP_MIN: i64 = 15;

/// What every tool reads: the folders, Nextcloud, the index and the servers.
pub struct Docs {
    /// Read through live(), changed through set() only.
    pub live: RwLock<Arc<Live>>,
    /// Where the page saves the settings; empty, they are not saved.
    pub settings_file: PathBuf,
    pub nextcloud: Option<Nextcloud>,
    pub index_dir: PathBuf,
    pub embed_url: String,
    pub embed_model: String,
    pub query_prefix: &'static str,
    pub rerank_url: String,
    pub http: reqwest::Client,
    /// None when no speech server is set: transcribe_file is not offered.
    pub speech: Option<Arc<crate::speech::Speech>>,
}

/// What the page can change while the server runs: its settings, and each
/// user's folders with the filters they give.
pub struct Live {
    pub settings: Settings,
    pub users: BTreeMap<String, UserFolders>,
}

impl Docs {
    /// The settings and folders now; a call keeps the one it took.
    pub fn live(&self) -> Arc<Live> {
        Arc::clone(&self.live.read().unwrap_or_else(|e| e.into_inner()))
    }

    /// Checked, saved, then in use for every call that starts after.
    pub fn set(&self, settings: Settings) -> Result<(), String> {
        settings.check()?;
        let mut live = self.live.write().unwrap_or_else(|e| e.into_inner());
        settings.save(&self.settings_file)?;
        let mut users = live.users.clone();
        for own in users.values_mut() {
            settings.apply(own);
        }
        *live = Arc::new(Live { settings, users });
        Ok(())
    }
}

/// What a token opens: one user, and all or some of their folders.
#[derive(Clone, Debug)]
pub struct Grant {
    pub user: String,
    pub folders: Vec<(String, String)>,
}

/// A tool call: what it reads, and who asks.
#[derive(Clone)]
pub struct Ctx {
    pub docs: Arc<Docs>,
    pub grant: Arc<Grant>,
    /// Taken when the call starts, so one call sees one set of filters.
    pub live: Arc<Live>,
}

/// What a tool returns: text, or a picture.
pub enum Reply {
    Text(String),
    Image { data: Vec<u8>, mime: String },
}

type ToolResult<T> = Result<T, String>;

impl Ctx {
    fn own(&self) -> &UserFolders {
        &self.live.users[&self.grant.user]
    }

    fn labels(&self) -> Vec<&str> {
        self.grant.folders.iter().map(|(l, _)| l.as_str()).collect()
    }

    fn tree(&self) -> Tree<'_> {
        Tree::new(
            &self.grant.folders,
            &self.own().rules,
            self.docs.nextcloud.as_ref(),
        )
    }

    fn no_folder(&self, path: &str, first: &str) -> String {
        format!(
            "{path}: no folder named {}. Folders: {}.",
            py_repr(first),
            self.labels().join(", ")
        )
    }

    /// The Item behind a tool path, or an error. "" means the folder list, None.
    fn resolve(&self, path: &str) -> ToolResult<Option<Item>> {
        let parts = split(path);
        let Some(first) = parts.first() else {
            return Ok(None);
        };
        if parts
            .iter()
            .any(|p| p == ".." || hidden(p) || p.contains('\0'))
        {
            return Err(format!("{path}: hidden names and .. are not allowed."));
        }
        if !self.labels().contains(&first.as_str()) {
            return Err(self.no_folder(path, first));
        }
        // A filter also hides that a file exists: left out reads as missing.
        match self.tree().item(first, &parts[1..]) {
            Ok(Some(item)) => Ok(Some(item)),
            Ok(None) | Err(Error::NotFound) => Err(format!("{path}: not found.")),
            Err(e) => Err(format!("{path}: {e}")),
        }
    }
}

/// Runs blocking work, the folders or Nextcloud, off the event loop: a
/// Nextcloud that hangs must not stall the other requests.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> ToolResult<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| format!("internal error: {e}"))
}

pub fn split(path: &str) -> Vec<String> {
    path.py_trim()
        .trim_matches('/')
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .map(String::from)
        .collect()
}

fn date(ns: i64) -> String {
    Local.timestamp_nanos(ns).format("%Y-%m-%d").to_string()
}

/// One listing line: kind, size, date and time, path, and for a recording
/// whether it is transcribed.
fn describe(ctx: &Ctx, item: &Item) -> String {
    let when = Local
        .timestamp_nanos(item.mtime_ns)
        .format("%Y-%m-%d %H:%M");
    if item.is_dir {
        return format!("dir             {when}  {}/", item.shown);
    }
    let state = transcript_state(ctx, item)
        .map(|s| format!("  ({s})"))
        .unwrap_or_default();
    format!(
        "file {:>9}  {when}  {}{state}",
        human(item.size as f64),
        item.shown
    )
}

/// The speech cache's key for a recording of the folders, by engine name.
fn recording_key(ctx: &Ctx, item: &Item, language: &str, engine: String) -> String {
    speech::key(&[
        &ctx.grant.user,
        &item.shown,
        &item.size.to_string(),
        &item.mtime_ns.to_string(),
        language,
        &engine,
    ])
}

/// Whether a recording is being transcribed, or done, on any engine with
/// the language detected, so an agent listing a folder sees work going.
fn transcript_state(ctx: &Ctx, item: &Item) -> Option<&'static str> {
    let speech = ctx.docs.speech.as_ref()?;
    if !speech::AUDIO_SUFFIXES.contains(&suffix(&item.shown).as_str()) {
        return None;
    }
    let mut done = false;
    for name in speech.engines() {
        let key = recording_key(ctx, item, "", speech.name(speech.engine(name).ok()?));
        match speech.look(&key) {
            speech::Look::Busy { .. } => return Some("transcribing"),
            speech::Look::Done(_) => done = true,
            _ => {}
        }
    }
    done.then_some("transcribed")
}

pub fn human(mut size: f64) -> String {
    for unit in ["B", "KB", "MB", "GB"] {
        if size < 1024.0 || unit == "GB" {
            return if unit == "B" {
                format!("{size:.0} {unit}")
            } else {
                format!("{size:.1} {unit}")
            };
        }
        size /= 1024.0;
    }
    unreachable!()
}

/// Lower case without accents, so "factures energie" finds "Factures_Énergie".
fn fold(text: &str) -> String {
    text.to_lowercase()
        .nfkd()
        .filter(|c| canonical_combining_class(*c) == 0)
        .collect()
}

fn words_of(text: &str) -> String {
    fold(text).replace(['_', '-'], " ")
}

/// List one folder: its subfolders, then its files with size and date.
pub async fn list_folder(ctx: &Ctx, path: String) -> ToolResult<String> {
    let c = ctx.clone();
    blocking(move || {
        let Some(folder) = c.resolve(&path)? else {
            let own = c.own();
            return Ok(c
                .grant
                .folders
                .iter()
                .map(|(l, _)| {
                    format!(
                        "dir  {l}/{}",
                        if own.writable.contains(l) {
                            " (writable)"
                        } else {
                            ""
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"));
        };
        if !folder.is_dir {
            return Err(format!("{path}: is a file; read it with read_file."));
        }
        let mut items = c
            .tree()
            .children(&folder)
            .map_err(|e| format!("{path}: {e}"))?;
        items.sort_by_key(|i| (!i.is_dir, i.shown.to_lowercase()));
        let mut lines: Vec<String> = items
            .iter()
            .take(MAX_LIST)
            .map(|i| describe(&c, i))
            .collect();
        if items.len() > MAX_LIST {
            lines.push(format!(
                "[{} more not shown; use find_files]",
                items.len() - MAX_LIST
            ));
        }
        if lines.is_empty() {
            return Ok(format!("{}/ is empty.", folder.shown));
        }
        Ok(lines.join("\n"))
    })
    .await?
}

/// Find files and folders whose path contains every word of the query.
pub async fn find_files(ctx: &Ctx, query: String, path: String) -> ToolResult<String> {
    let words: Vec<String> = py_split(&words_of(&query)).map(String::from).collect();
    if words.is_empty() {
        return Err("query is empty.".into());
    }
    let c = ctx.clone();
    blocking(move || {
        let start = c.resolve(&path)?;
        let mut tree = c.tree();
        let mut found = Vec::new();
        let mut notes = Vec::new();
        let mut starts = Vec::new();
        match start {
            Some(item) => starts.push(Some(item)),
            None => {
                for (label, _) in c.grant.folders.iter() {
                    match tree.item(label, &[]) {
                        Ok(top) => starts.push(top),
                        Err(e) => notes.push(format!("[{label}: {e}]")),
                    }
                }
            }
        }
        for top in starts.into_iter().flatten() {
            let items = match tree.walk(&top) {
                Ok(items) => items,
                Err(e) => {
                    notes.push(format!("[{}: {e}]", top.shown));
                    continue;
                }
            };
            for item in items {
                let name = words_of(&item.shown);
                if words.iter().all(|w| name.contains(w.as_str())) {
                    found.push(describe(&c, &item));
                    if found.len() > MAX_FOUND {
                        return Ok(
                            found[..MAX_FOUND].join("\n") + "\n[more matches; narrow the query]"
                        );
                    }
                }
            }
        }
        notes.extend(
            tree.unlisted
                .iter()
                .map(|s| format!("[{s}: Nextcloud did not list it]")),
        );
        found.extend(notes);
        if found.is_empty() {
            return Ok(format!(
                "Nothing matches {}. This looks at names only; to find documents about it, \
                 use search_documents with a sentence describing what they say.",
                py_repr(&query)
            ));
        }
        Ok(found.join("\n"))
    })
    .await?
}

/// A slice of text with a note saying how to read on.
fn cut(text: &str, offset: usize, max_chars: usize) -> String {
    let total = text.chars().count();
    let mut part: String = text.chars().skip(offset).take(max_chars).collect();
    if offset + max_chars < total {
        let shown = part.chars().count();
        part += &format!(
            "\n\n[characters {offset}-{} of {total}; continue with offset={}]",
            offset + shown,
            offset + max_chars
        );
    }
    part
}

fn pdf_text(
    source: crate::folders::Source,
    page: i64,
    pages: usize,
) -> Result<Result<String, String>, String> {
    let (total, texts) = pdf_pages(
        source,
        page.max(1) as usize,
        Some(if page < 1 { 0 } else { pages }),
    )?;
    if page < 1 || page as usize > total {
        return Ok(Err(format!(
            "page {page} is out of range; the PDF has {total} pages."
        )));
    }
    let page = page as usize;
    let last = page + texts.len() - 1;
    let chunks: Vec<String> = texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let t = t.py_trim();
            let t = if t.is_empty() {
                "[no text on this page: a scan or an image]"
            } else {
                t
            };
            format!("--- page {} ---\n{t}", page + i)
        })
        .collect();
    let mut head = format!("{total} pages; pages {page}-{last} below.");
    if last < total {
        head += &format!(" Continue with page={}.", last + 1);
    }
    Ok(Ok(format!("{head}\n\n{}", chunks.join("\n\n"))))
}

/// Read one file: text, Markdown, PDF, Word, Excel, PowerPoint, OpenDocument,
/// EPUB, email (.eml) or an image.
pub async fn read_file(
    ctx: &Ctx,
    path: String,
    page: i64,
    pages: i64,
    offset: i64,
    max_chars: i64,
) -> ToolResult<Reply> {
    let c = ctx.clone();
    blocking(move || {
        let item = match c.resolve(&path)? {
            Some(item) if !item.is_dir => item,
            _ => {
                let shown = if path.is_empty() { "(empty)" } else { &path };
                return Err(format!("{shown}: is a folder; list it with list_folder."));
            }
        };
        let ext = suffix(&item.shown);
        let image = image_format(&ext);
        let readable = image.is_some()
            || DOCUMENT_SUFFIXES.contains(&ext.as_str())
            || TEXT_SUFFIXES.contains(&ext.as_str())
            || ext == ".pdf";
        if !readable {
            let what = if ext.is_empty() {
                "this file type"
            } else {
                &ext
            };
            return Err(format!("{path}: {what} cannot be read as text."));
        }
        if image.is_some() && item.size as u64 > MAX_IMAGE_BYTES {
            return Err(format!(
                "{path}: the image is larger than {}.",
                human(MAX_IMAGE_BYTES as f64)
            ));
        }
        let pages = pages.clamp(1, MAX_PDF_PAGES as i64) as usize;
        let offset = offset.max(0) as usize;
        let max_chars = max_chars.clamp(1, MAX_CHARS as i64) as usize;
        let limit = if image.is_some() {
            MAX_IMAGE_BYTES
        } else {
            MAX_FETCH_BYTES
        };
        let failed = |e: String| format!("{path}: {e}");
        let mut f = c.tree().open(&item, limit).map_err(|e| match e {
            Error::NotFound => format!("{path}: not found."),
            e => failed(e.to_string()),
        })?;
        use std::io::Read;
        if let Some(format) = image {
            let mut data = Vec::new();
            f.read_to_end(&mut data)
                .map_err(|e| failed(crate::folders::io_message(&e)))?;
            return Ok(Reply::Image {
                data,
                mime: format!("image/{format}"),
            });
        }
        if ext == ".pdf" {
            return pdf_text(f, page, pages).map_err(failed)?.map(Reply::Text);
        }
        if DOCUMENT_SUFFIXES.contains(&ext.as_str()) {
            return Ok(Reply::Text(cut(
                &document_text(f, &ext).map_err(failed)?,
                offset,
                max_chars,
            )));
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data)
            .map_err(|e| failed(crate::folders::io_message(&e)))?;
        Ok(Reply::Text(cut(
            &String::from_utf8_lossy(&data),
            offset,
            max_chars,
        )))
    })
    .await?
}

/// Queues a recording of the folders for transcription, unless it is done
/// or queued already; its key in the speech cache.
/// A recording that failed is tried again only with `retry`: otherwise each
/// call would start it over and never say why.
pub async fn transcribe(
    ctx: &Ctx,
    path: String,
    engine: String,
    language: String,
    retry: bool,
) -> ToolResult<String> {
    let speech = ctx
        .docs
        .speech
        .clone()
        .ok_or("transcription is not set up on this server.")?;
    let engine = speech.engine(&engine)?;
    let language = match language.trim() {
        "" | "auto" => String::new(),
        given => speech::language_code(given)
            .ok_or_else(|| format!("language: {} is not one whisper knows.", py_repr(given)))?
            .to_string(),
    };
    let c = ctx.clone();
    let item = blocking(move || match c.resolve(&path)? {
        Some(item) if !item.is_dir => Ok(item),
        _ => {
            let shown = if path.is_empty() { "(empty)" } else { &path };
            Err(format!("{shown}: is a folder; list it with list_folder."))
        }
    })
    .await??;
    let ext = suffix(&item.shown);
    if !speech::AUDIO_SUFFIXES.contains(&ext.as_str()) {
        return Err(format!(
            "{}: not a recording; these are: {}.",
            item.shown,
            speech::AUDIO_SUFFIXES.join(" ")
        ));
    }
    let cloud = matches!(item.location, crate::folders::Location::Cloud(_));
    let limit = if cloud {
        MAX_FETCH_BYTES as i64
    } else {
        speech::MAX_AUDIO_BYTES
    };
    if item.size > limit {
        return Err(format!(
            "{}: larger than {}, the most transcribed from {}.",
            item.shown,
            human(limit as f64),
            if cloud { "Nextcloud" } else { "a folder" }
        ));
    }
    let key_of = |engine| recording_key(ctx, &item, &language, speech.name(engine));
    let key = key_of(engine);
    match speech.look(&key) {
        speech::Look::Done(_) => return Ok(key),
        speech::Look::Failed { error, at } if !retry => {
            return Err(format!(
                "{error} It failed at {} of the recording; call again with retry true to try again.",
                speech::clock(at)
            ));
        }
        _ => {}
    }
    // One recording, one job (B-M-7): one going under another engine is the
    // one followed. A finished one is not: another engine gives another text.
    for other in speech.engines() {
        let other = key_of(speech.engine(other)?);
        if other != key && matches!(speech.look(&other), speech::Look::Busy { .. }) {
            return Ok(other);
        }
    }
    let c = ctx.clone();
    let shown = item.shown.clone();
    speech.start(speech::Job {
        key: key.clone(),
        shown,
        engine,
        language,
        open: Box::new(move || open_recording(&c, &item)),
    })?;
    Ok(key)
}

/// The recording when its turn comes, maybe hours after the call: checked
/// again as read_file checks a path, unchanged since, and on disk opened
/// without following a link or waiting on a pipe.
fn open_recording(c: &Ctx, asked: &Item) -> ToolResult<std::fs::File> {
    let item = match c.resolve(&asked.shown)? {
        Some(item) if !item.is_dir => item,
        _ => return Err(format!("{}: not found.", asked.shown)),
    };
    if item.size != asked.size || item.mtime_ns != asked.mtime_ns {
        return Err(format!(
            "{}: changed since it was asked for; ask again.",
            item.shown
        ));
    }
    let failed = |e: std::io::Error| format!("{}: {}", item.shown, crate::folders::io_message(&e));
    match &item.location {
        crate::folders::Location::Disk(real) => {
            use std::os::unix::fs::OpenOptionsExt;
            let flags = nix::fcntl::OFlag::O_NOFOLLOW | nix::fcntl::OFlag::O_NONBLOCK;
            let f = std::fs::File::options()
                .read(true)
                .custom_flags(flags.bits())
                .open(real)
                .map_err(failed)?;
            if !f.metadata().map_err(failed)?.is_file() {
                return Err(format!("{}: not a regular file.", item.shown));
            }
            Ok(f)
        }
        crate::folders::Location::Cloud(_) => match c.tree().open(&item, MAX_FETCH_BYTES) {
            Ok(Source::Disk(f)) => Ok(f),
            Ok(Source::Fetched(data)) => speech::spill(data),
            Err(Error::NotFound) => Err(format!("{}: not found.", item.shown)),
            Err(e) => Err(format!("{}: {e}", item.shown)),
        },
    }
}

/// What transcribe_file is asked for.
pub struct Transcription {
    pub path: String,
    pub engine: String,
    pub language: String,
    pub timestamps: bool,
    pub retry: bool,
    pub offset: i64,
    pub max_chars: i64,
    /// A new text file in a writable folder to save the transcript to; empty, none.
    pub save_to: String,
}

/// Transcribes a recording, waiting up to RUN_WAIT_S; the text once done,
/// paged like read_file's, or how far it is.
pub async fn transcribe_file(ctx: &Ctx, a: Transcription) -> ToolResult<String> {
    let Transcription {
        path,
        engine,
        language,
        timestamps,
        retry,
        offset,
        max_chars,
        save_to,
    } = a;
    if !save_to.is_empty() {
        writable_parts(ctx, &save_to)?;
    }
    let key = transcribe(ctx, path.clone(), engine, language, retry).await?;
    let speech = ctx.docs.speech.clone().ok_or("no speech server.")?;
    let mut look = speech.look(&key);
    for _ in 0..RUN_WAIT_S {
        if !matches!(look, speech::Look::Busy { .. }) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        look = speech.look(&key);
    }
    match look {
        speech::Look::Done(t) => {
            let mut head = format!(
                "{}: {} of audio, language {}, transcribed on {}.",
                t.shown,
                speech::clock(t.duration),
                if t.language.is_empty() {
                    "unknown"
                } else {
                    &t.language
                },
                t.engines.join(" and ")
            );
            if !t.note.is_empty() {
                head += &format!(" {}", t.note);
            }
            let text = speech::render(&t, timestamps);
            if !save_to.is_empty() {
                if current_text(ctx, &save_to).await?.is_some() {
                    return Err(format!(
                        "{save_to}: exists already; choose another name. The transcript is kept: \
                         calling again gives it at once."
                    ));
                }
                let saved = write(ctx, save_to, Some(format!("{head}\n\n{text}\n"))).await?;
                return Ok(format!(
                    "{head}\n{saved} Read it with read_file. Its start:\n\n{}",
                    cut(&text, 0, SAVED_PREVIEW)
                ));
            }
            let offset = offset.max(0) as usize;
            let max_chars = max_chars.clamp(1, MAX_CHARS as i64) as usize;
            Ok(format!("{head}\n\n{}", cut(&text, offset, max_chars)))
        }
        speech::Look::Busy {
            running,
            ahead,
            done,
            total,
            left,
            on,
            note,
        } => {
            let state = if running {
                let left = left
                    .map(|d| format!(", about {} minutes left", d.as_secs() / 60 + 1))
                    .unwrap_or_default();
                let note = if note.is_empty() {
                    note
                } else {
                    format!(". {}", note.trim_end_matches('.'))
                };
                format!(
                    "transcribing on {on}, {} of {} done{left}{note}",
                    speech::clock(done),
                    speech::clock(total)
                )
            } else {
                format!("waiting behind {ahead} other recording(s)")
            };
            Ok(format!(
                "{path}: {state}. This is not an error. Do the other steps now, then call \
                 transcribe_file again with the same path: what is done is kept."
            ))
        }
        speech::Look::Failed { error, at } => Err(format!(
            "{error} It failed at {} of the recording; call again with retry true to try again.",
            speech::clock(at)
        )),
        speech::Look::Stopped { .. } | speech::Look::Unknown => Err(format!(
            "{path}: the transcription stopped; call again to carry on."
        )),
    }
}

/// Local midnight of a day such as 2025-03-31, in nanoseconds.
fn day(text: &str, name: &str) -> ToolResult<i64> {
    let bad = || format!("{name}: {} is not a date like 2025-03-31.", py_repr(text));
    let date = chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").map_err(|_| bad())?;
    let midnight = date.and_hms_opt(0, 0, 0).ok_or_else(bad)?;
    let local = Local
        .from_local_datetime(&midnight)
        .earliest()
        .ok_or_else(bad)?;
    Ok(local.timestamp() * 1_000_000_000)
}

/// What the index holds for a query, for search to order and show.
struct Found {
    meta: BTreeMap<String, String>,
    rebuilding: bool,
    ids: Vec<i64>,
    /// id: (path, page, mtime_ns, text)
    rows: BTreeMap<i64, (String, i64, i64, String)>,
}

/// Passage ids, best first, by meaning and by keywords, merged by reciprocal rank.
/// `stemmed`: the index holds the stems of the current rule (`index::STEMS`).
fn ranked(
    db: &rusqlite::Connection,
    query: &str,
    vector: Option<&[f32]>,
    stemmed: bool,
    clause: &str,
    args: &[Sql],
) -> rusqlite::Result<Vec<i64>> {
    let mut scores: Vec<(i64, f64)> = Vec::new();
    if let Some(vector) = vector {
        let sql =
            format!("SELECT p.id, p.vector FROM passages p JOIN files f ON f.id = p.file {clause}");
        let mut stmt = db.prepare(&sql)?;
        let rows: Vec<(i64, f32)> = stmt
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    embed::dot(&embed::from_blob(&r.get::<_, Vec<u8>>(1)?), vector),
                ))
            })?
            .collect::<Result<_, _>>()?;
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| {
            rows[b]
                .1
                .partial_cmp(&rows[a].1)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        for (rank, i) in order.into_iter().take(50).enumerate() {
            scores.push((rows[i].0, 1.0 / (RRF_K + rank as f64)));
        }
    }
    // The query's stems once the index holds them, else its words as typed.
    // Not both: two keyword lists outweigh the one by meaning.
    let (table, words): (&str, Vec<String>) = if stemmed {
        let mut seen = std::collections::HashSet::new();
        let stems = index::stems(query);
        let words = stems
            .split(' ')
            .filter(|s| !s.is_empty() && seen.insert(*s))
            .map(|s| format!("\"{s}\""))
            .collect();
        ("passages_stems", words)
    } else {
        let words = py_split(query)
            .filter(|w| w.chars().any(char::is_alphanumeric))
            .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
            .collect();
        ("passages_fts", words)
    };
    if !words.is_empty() {
        let sql = format!(
            "SELECT p.id FROM {table} JOIN passages p ON p.id = {table}.rowid \
             JOIN files f ON f.id = p.file {clause} AND {table} MATCH ? ORDER BY bm25({table}) LIMIT 50"
        );
        let mut all = args.to_vec();
        all.push(Sql::Text(words.join(" OR ")));
        let mut stmt = db.prepare(&sql)?;
        let ids: Vec<i64> = stmt
            .query_map(rusqlite::params_from_iter(&all), |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        for (rank, id) in ids.into_iter().enumerate() {
            let score = 1.0 / (RRF_K + rank as f64);
            match scores.iter_mut().find(|(i, _)| *i == id) {
                Some((_, s)) => *s += score,
                None => scores.push((id, score)),
            }
        }
    }
    scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    Ok(scores.into_iter().map(|(id, _)| id).collect())
}

/// One result of a search: the best passage of a file.
#[derive(serde::Serialize)]
pub struct Hit {
    /// The file's path, with ", page N" for a page of a PDF.
    pub place: String,
    pub date: String,
    pub text: String,
}

/// What a search found, best first, and what limited it.
#[derive(serde::Serialize)]
pub struct Search {
    pub updated: String,
    pub notes: Vec<&'static str>,
    pub hits: Vec<Hit>,
}

/// Find passages of documents by what they say, in the user's words.
pub async fn search_documents(
    ctx: &Ctx,
    query: String,
    path: String,
    after: String,
    before: String,
    limit: i64,
) -> ToolResult<String> {
    let query = query.py_trim().to_string();
    let found = search(ctx, query.clone(), path, after, before, limit).await?;
    let mut head = format!("[index updated {}]\n", found.updated);
    for note in &found.notes {
        head += &format!("[{note}]\n");
    }
    head += "\n";
    // Small models send a word or two, which finds little by meaning.
    let hint = if py_split(&query).count() <= 2 {
        "\n\n[One or two words find little by meaning; a sentence describing the passage, \
         such as \"the letter about the rent increase\", finds more.]"
    } else {
        ""
    };
    if found.hits.is_empty() {
        return Ok(format!(
            "{head}Nothing matches {}.{hint}\n\n\
             [To find a file by its name, use find_files; to browse, list_folder.]",
            py_repr(&query)
        ));
    }
    let blocks: Vec<String> = found
        .hits
        .iter()
        .map(|h| format!("--- {} ({}) ---\n{}", h.place, h.date, h.text))
        .collect();
    Ok(head + &blocks.join("\n\n") + hint)
}

/// The search behind search_documents and the page's Search tab: the best
/// passage of each file, at most limit of them.
pub async fn search(
    ctx: &Ctx,
    query: String,
    path: String,
    after: String,
    before: String,
    limit: i64,
) -> ToolResult<Search> {
    let query = query.py_trim().to_string();
    if query.is_empty() {
        return Err("query is empty.".into());
    }
    let db_path = ctx
        .docs
        .index_dir
        .join(format!("{}.sqlite", ctx.grant.user));
    if !db_path.exists() {
        return Err("the search index is not built yet; use find_files meanwhile.".into());
    }
    let parts = split(&path);
    if parts.iter().any(|p| p == ".." || hidden(p)) {
        return Err(format!("{path}: hidden names and .. are not allowed."));
    }
    if let Some(first) = parts.first()
        && !ctx.labels().contains(&first.as_str())
    {
        return Err(ctx.no_folder(&path, first));
    }
    // The index holds all the user's folders; a token may open only some of them.
    let labels = ctx.labels();
    let mut clauses = vec![
        "f.status = 'indexed'".to_string(),
        "kept(f.path)".to_string(),
        format!(
            "substr(f.path, 1, instr(f.path, '/') - 1) IN ({})",
            vec!["?"; labels.len()].join(",")
        ),
    ];
    let mut args: Vec<Sql> = labels.iter().map(|l| Sql::Text(l.to_string())).collect();
    if !parts.is_empty() {
        let prefix = parts.join("/");
        clauses.push("(f.path = ? OR substr(f.path, 1, ?) = ?)".into());
        args.push(Sql::Text(prefix.clone()));
        args.push(Sql::Integer(prefix.chars().count() as i64 + 1));
        args.push(Sql::Text(format!("{prefix}/")));
    }
    if !after.is_empty() {
        clauses.push("f.mtime_ns >= ?".into());
        args.push(Sql::Integer(day(&after, "after")?));
    }
    if !before.is_empty() {
        clauses.push("f.mtime_ns < ?".into());
        args.push(Sql::Integer(day(&before, "before")? + 86_400_000_000_000));
    }
    let clause = format!("WHERE {}", clauses.join(" AND "));

    let vector = embed::embed_query(
        &ctx.docs.http,
        &ctx.docs.embed_url,
        &format!("{}{query}", ctx.docs.query_prefix),
    )
    .await;
    let c = ctx.clone();
    let q = query.clone();
    let asked = vector.clone();
    let found = blocking(move || -> ToolResult<Found> {
        let failed = |e: rusqlite::Error| format!("the search index could not be read: {e}");
        let db = index::connect(&db_path, true).map_err(failed)?;
        // Passages of files a filter now leaves out, until the next index run drops them.
        let rules = c.own().rules.clone();
        db.create_scalar_function("kept", 1, FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC, move |f| {
            Ok(kept(&rules, &f.get::<String>(0)?, false))
        })
        .map_err(failed)?;
        let meta: BTreeMap<String, String> = db
            .prepare("SELECT key, value FROM meta")
            .and_then(|mut s| s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect())
            .map_err(failed)?;
        // A label now on another path: its text in the index is not what read_file
        // reaches. A folder the index does not know yet just has no passages.
        let indexed: BTreeMap<String, Value> = meta.get("folders").and_then(|f| serde_json::from_str(f).ok()).unwrap_or_default();
        if c.grant.folders.iter().any(|(l, real)| indexed.get(l).is_some_and(|v| v.as_str() != Some(real))) {
            return Err("the search index is being rebuilt after a change of folders; use find_files meanwhile.".into());
        }
        // Vectors of another model: comparing them with this query means nothing,
        // and fails outright when their sizes differ.
        let rebuilding = !meta.get("model").is_some_and(|m| m.starts_with(&format!("{}/", c.docs.embed_model)));
        let vector = if rebuilding { None } else { asked };
        let stemmed = meta.get("stems").is_some_and(|s| s == index::STEMS);
        let mut ids = ranked(&db, &q, vector.as_deref(), stemmed, &clause, &args).map_err(failed)?;
        ids.truncate(50);
        let sql = format!(
            "SELECT p.id, f.path, p.page, f.mtime_ns, p.text FROM passages p JOIN files f ON f.id = p.file WHERE p.id IN ({})",
            vec!["?"; ids.len()].join(",")
        );
        let rows = db
            .prepare(&sql)
            .and_then(|mut s| {
                s.query_map(rusqlite::params_from_iter(&ids), |r| {
                    Ok((r.get(0)?, (r.get(1)?, r.get::<_, Option<i64>>(2)?.unwrap_or(0), r.get(3)?, r.get(4)?)))
                })?
                .collect()
            })
            .map_err(failed)?;
        Ok(Found { meta, rebuilding, ids, rows })
    })
    .await??;
    let rebuilding = found.rebuilding;
    let meaning = !rebuilding && vector.is_some();
    let rows = &found.rows;
    // Overlapping passages of one page are one candidate, its best one.
    let mut seen = std::collections::HashSet::new();
    let mut pages: Vec<i64> = found
        .ids
        .iter()
        .copied()
        .filter(|id| seen.insert((rows[id].0.clone(), rows[id].1)))
        .collect();
    let mut reranked = None;
    if !ctx.docs.rerank_url.is_empty() && pages.len() > 1 {
        let docs: Vec<String> = pages
            .iter()
            .take(RERANK_CANDIDATES)
            .map(|id| {
                let folders = rows[id].0.rsplit_once('/').map_or("", |(dir, _)| dir);
                format!(
                    "{folders}/{}",
                    rows[id].3.chars().take(RERANK_CHARS).collect::<String>()
                )
            })
            .collect();
        reranked = embed::rerank(&ctx.docs.http, &ctx.docs.rerank_url, &query, &docs).await;
        if let Some(order) = &reranked {
            // Both places count, by reciprocal rank: the reranker's and the merge's.
            let mut mixed: Vec<(f64, usize)> = order
                .iter()
                .enumerate()
                .map(|(r, &i)| {
                    (
                        1.0 / (RRF_K + r as f64) + RERANK_KEEP / (RRF_K + i as f64),
                        i,
                    )
                })
                .collect();
            mixed.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
            let head: Vec<i64> = mixed.iter().map(|&(_, i)| pages[i]).collect();
            let tail = pages.split_off(docs.len());
            pages = head;
            pages.extend(tail);
        }
    }
    // The best passage stands for its file, so one long document cannot fill the list.
    let mut files = std::collections::HashSet::new();
    let best: Vec<i64> = pages
        .iter()
        .copied()
        .filter(|id| files.insert(rows[id].0.clone()))
        .collect();
    let limit = limit.clamp(1, MAX_RESULTS as i64) as usize;
    let mut notes = Vec::new();
    if rebuilding {
        notes.push("the index is being rebuilt for a new embedding model; keyword matches only");
    } else if !meaning {
        notes.push("search by meaning is unavailable; keyword matches only");
    }
    if !ctx.docs.rerank_url.is_empty() && pages.len() > 1 && reranked.is_none() {
        notes.push("ranking by relevance is unavailable; results in a rougher order");
    }
    let hits = best
        .iter()
        .take(limit)
        .map(|id| {
            let (shown, page, mtime_ns, text) = &rows[id];
            let place = if *page != 0 {
                format!("{shown}, page {page}")
            } else {
                shown.clone()
            };
            Hit {
                place,
                date: date(*mtime_ns),
                text: text.clone(),
            }
        })
        .collect();
    Ok(Search {
        updated: found
            .meta
            .get("updated")
            .cloned()
            .unwrap_or_else(|| "?".into()),
        notes,
        hits,
    })
}

/// "indexed", or what else the published index says of a file.
fn indexed_status(db: &rusqlite::Connection, shown: &str) -> String {
    let row = db.query_row(
        "SELECT status, error FROM files WHERE path = ?",
        [shown],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    );
    match row {
        Ok((status, Some(error))) if status == "failed" => format!("failed: {error}"),
        Ok((status, _)) if status == "needs_ocr" => {
            "waiting for OCR, at the next reading of scans; not searchable yet".into()
        }
        Ok((status, _)) => status,
        Err(_) => "not in the index".into(),
    }
}

/// Ask the index unit for a run of these files, or of all the folders.
///
/// The server cannot write the index or start a unit: it leaves a request
/// in <index dir>/requests, the one place it may write there, and the
/// index's path unit starts a run. Refused in the quiet hours, and when
/// MAX_REQUESTS wait already. A run of files is waited for, up to RUN_WAIT_S.
pub async fn run_index(ctx: &Ctx, files: Vec<String>) -> ToolResult<String> {
    if files.len() > MAX_RUN_FILES {
        return Err(format!(
            "at most {MAX_RUN_FILES} files at a time; an empty list asks for all the folders."
        ));
    }
    let c = ctx.clone();
    let shown = blocking(move || -> ToolResult<Vec<String>> {
        let mut shown = Vec::new();
        for path in files {
            match c.resolve(&path)? {
                Some(item) if !item.is_dir => shown.push(item.shown),
                _ => {
                    return Err(format!(
                        "{path}: is a folder; name its files, or ask for all the folders with an empty list."
                    ));
                }
            }
        }
        Ok(shown)
    })
    .await??;
    let quiet = &ctx.live.settings.quiet;
    if calendar::quiet_now(quiet) {
        let end = quiet.split('-').nth(1).unwrap_or("").trim();
        return Err(format!(
            "the index does not run in its quiet hours, {quiet}; the next run after {end}:00 picks the changes up."
        ));
    }
    let base = ctx.docs.index_dir.join(&ctx.grant.user);
    // A run of everything walks every folder: not again within minutes of the last one.
    if shown.is_empty() {
        let started = index::read_status(&base)
            .get("full_started")
            .and_then(Value::as_str)
            .and_then(|t| chrono::NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M").ok())
            .and_then(|t| Local.from_local_datetime(&t).earliest());
        if let Some(started) = started
            && Local::now() - started < chrono::Duration::minutes(FULL_RUN_GAP_MIN)
        {
            let again = started + chrono::Duration::minutes(FULL_RUN_GAP_MIN);
            return Err(format!(
                "a run of all the folders started at {}; ask again after {}, or name the files.",
                started.format("%H:%M"),
                again.format("%H:%M")
            ));
        }
    }
    let spool = ctx.docs.index_dir.join("requests");
    let mut waiting = 0;
    let mut oldest = std::time::Duration::ZERO;
    for entry in std::fs::read_dir(&spool)
        .map_err(|e| {
            format!(
                "the index takes no request: {}",
                crate::folders::io_message(&e)
            )
        })?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
    {
        waiting += 1;
        let age = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        oldest = oldest.max(age.unwrap_or_default());
    }
    if oldest.as_secs() > STALE_REQUEST_S {
        return Err(format!(
            "a request has waited {} minutes: the index unit is not taking them; see Index runs on the app's page.",
            oldest.as_secs() / 60
        ));
    }
    if waiting >= MAX_REQUESTS {
        return Err(format!(
            "{waiting} index requests are waiting already; the next run takes them all."
        ));
    }
    let name = format!(
        "{}-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default(),
        std::process::id()
    );
    let request = spool.join(format!("{name}.json"));
    // Named .json only once whole: the path unit and the indexer look at .json files.
    let tmp = spool.join(format!(".{name}.tmp"));
    let body = serde_json::json!({"user": ctx.grant.user, "files": shown});
    std::fs::write(&tmp, body.to_string())
        .and_then(|()| std::fs::rename(&tmp, &request))
        .map_err(|e| {
            format!(
                "the request could not be left: {}",
                crate::folders::io_message(&e)
            )
        })?;
    if shown.is_empty() {
        let status = index::read_status(&base);
        let state = if status.get("result").and_then(Value::as_str) == Some("running") {
            "activating"
        } else {
            "inactive"
        };
        let unit = "cheruby-docs-mcp-index";
        return Ok(format!(
            "An index run of all the folders is asked for; it redoes only what changed.\n{}",
            crate::status::render(&status, state, None, unit)
        ));
    }
    // The indexer answers each request it took in the status file, run or
    // not; then the published index says how each file went.
    for _ in 0..RUN_WAIT_S {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let status = index::read_status(&base);
        let Some(answer) = status
            .get("answered")
            .and_then(|a| a.get(&name))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let head = if answer == "done" {
            "The index run is done.".to_string()
        } else {
            format!("The index run did not do it: {answer}")
        };
        let db_path = base.with_extension("sqlite");
        let shown = shown.clone();
        let lines = blocking(move || -> ToolResult<Vec<String>> {
            let db = index::connect(&db_path, true)
                .map_err(|e| format!("the search index could not be read: {e}"))?;
            Ok(shown
                .iter()
                .map(|s| format!("- {s}: {}", indexed_status(&db, s)))
                .collect())
        })
        .await??;
        return Ok(format!("{head}\n{}", lines.join("\n")));
    }
    Ok(format!(
        "The run is asked for, and has not ended within {RUN_WAIT_S} s: another run may be going. \
         This is not an error: search finds the files once it ends."
    ))
}

/// The parts of a path in a folder this token may write in, or an error.
fn writable_parts(ctx: &Ctx, path: &str) -> ToolResult<Vec<String>> {
    let parts = split(path);
    if parts
        .iter()
        .any(|p| p == ".." || hidden(p) || p.contains('\0'))
    {
        return Err(format!("{path}: hidden names and .. are not allowed."));
    }
    let own = ctx.own();
    let writable: Vec<&str> = ctx
        .labels()
        .into_iter()
        .filter(|l| own.writable.contains(*l))
        .collect();
    let listed = if writable.is_empty() {
        "none".to_string()
    } else {
        writable.join(", ")
    };
    if parts.len() < 2 {
        let shown = if path.is_empty() { "(empty)" } else { path };
        return Err(format!(
            "{shown}: name something inside a writable folder: {listed}."
        ));
    }
    if !ctx.labels().contains(&parts[0].as_str()) {
        return Err(format!(
            "{path}: no folder named {}. Writable folders: {listed}.",
            py_repr(&parts[0])
        ));
    }
    if !writable.contains(&parts[0].as_str()) {
        return Err(format!(
            "{} is read-only. Writable folders: {listed}.",
            parts[0]
        ));
    }
    Ok(parts)
}

/// What write_file returns, or, with content None, create_folder.
pub async fn write(ctx: &Ctx, path: String, content: Option<String>) -> ToolResult<String> {
    let parts = writable_parts(ctx, &path)?;
    let data = match content {
        None => None,
        Some(content) => {
            let ext = suffix(parts.last().map(String::as_str).unwrap_or(""));
            if !TEXT_SUFFIXES.contains(&ext.as_str()) {
                let mut known: Vec<&str> = TEXT_SUFFIXES.to_vec();
                known.sort_unstable();
                return Err(format!(
                    "{path}: only text files can be written: {}.",
                    known.join(", ")
                ));
            }
            if content.len() > MAX_WRITE_BYTES {
                return Err(format!(
                    "{path}: the content is larger than {}.",
                    human(MAX_WRITE_BYTES as f64)
                ));
            }
            Some(content.into_bytes())
        }
    };
    let c = ctx.clone();
    let p = parts.clone();
    let size = data.as_ref().map(Vec::len);
    let outcome = blocking(move || c.tree().write(&p[0], &p[1..], data.as_deref()))
        .await?
        .map_err(|e| format!("{path}: {e}"))?;
    let shown = parts.join("/");
    Ok(match (outcome, size) {
        ("exists", _) => format!("{shown}/ already exists."),
        (_, None) => format!("Created {shown}/."),
        (outcome, Some(size)) => {
            let mut word = outcome.to_string();
            word[..1].make_ascii_uppercase();
            format!("{word} {shown}, {}.", human(size as f64))
        }
    })
}

/// The text of a file in a writable folder, for edit_file, append and
/// save_to; None when there is no file there yet. It is read, then written
/// whole: two agents changing one file at once may lose one change.
async fn current_text(ctx: &Ctx, path: &str) -> ToolResult<Option<String>> {
    let parts = writable_parts(ctx, path)?;
    let c = ctx.clone();
    let path = path.to_string();
    blocking(move || {
        let item = match c.tree().item(&parts[0], &parts[1..]) {
            Ok(Some(item)) => item,
            Ok(None) | Err(Error::NotFound) => return Ok(None),
            Err(e) => return Err(format!("{path}: {e}")),
        };
        if item.is_dir {
            return Err(format!("{path}: is a folder."));
        }
        if item.size as usize > MAX_WRITE_BYTES {
            return Err(format!(
                "{path}: larger than {}, the most that can be written.",
                human(MAX_WRITE_BYTES as f64)
            ));
        }
        let mut data = Vec::new();
        use std::io::Read;
        c.tree()
            .open(&item, MAX_FETCH_BYTES)
            .map_err(|e| format!("{path}: {e}"))?
            .read_to_end(&mut data)
            .map_err(|e| format!("{path}: {}", crate::folders::io_message(&e)))?;
        String::from_utf8(data)
            .map(Some)
            .map_err(|_| format!("{path}: not UTF-8 text; rewrite it whole with write_file."))
    })
    .await?
}

/// What edit_file returns: the lines that hold `new` in place of `old`. Every
/// refusal opens with "Not changed:", since some clients drop the error flag
/// and a model then takes a refused edit for done.
pub async fn edit_file(ctx: &Ctx, path: String, old: String, new: String) -> ToolResult<String> {
    let edit = async {
        if old.is_empty() {
            return Err("old is empty: give the exact text to replace.".to_string());
        }
        let Some(text) = current_text(ctx, &path).await? else {
            return Err(format!("{path}: not found."));
        };
        let (text, answer) =
            replace_once(&path, &text, &old, &new).map_err(|e| format!("{path}: {e}"))?;
        write(ctx, path.clone(), Some(text)).await?;
        Ok(answer)
    };
    edit.await.map_err(|e| format!("Not changed: {e}"))
}

/// `text` with the one place holding `old` replaced by `new`, and the answer
/// showing it. Each level of `loosen` forgives more, and a level finding
/// `old` more than once refuses, so a loose match never picks between two
/// places.
fn replace_once(path: &str, text: &str, old: &str, new: &str) -> Result<(String, String), String> {
    const HOW: [&str; 4] = [
        "",
        "old matched once spaces at line ends were ignored.",
        "old matched once spaces at line starts and ends were ignored.",
        "old matched once spaces, quote styles and no-break spaces were ignored.",
    ];
    let space = |c: char| c != '\n' && c.is_whitespace();
    let line = |at: usize| text[..at].matches('\n').count() + 1;
    for level in 1..=4u8 {
        let (hay, spans) = loosen(text, level);
        let needle = loosen(old, level).0;
        let needle = match level {
            1 => needle.as_str(),
            2 => needle.trim_end(),
            _ => needle.trim(),
        };
        if needle.is_empty() {
            continue;
        }
        let found: Vec<usize> = hay.match_indices(needle).map(|(i, _)| i).collect();
        match found.len() {
            0 => continue,
            1 => {}
            n => {
                let at: Vec<String> = found
                    .iter()
                    .map(|&i| line(spans[i].0).to_string())
                    .collect();
                return Err(format!(
                    "old is in the file {n} times, at lines {}; give more of the text around the one to change.",
                    at.join(", ")
                ));
            }
        }
        let (mut start, mut end) = (spans[found[0]].0, spans[found[0] + needle.len() - 1].1);
        // Cover the spaces old had at its edges, so new's own indentation
        // and final newline are not doubled.
        if old.starts_with(char::is_whitespace) {
            start = text[..start].trim_end_matches(space).len();
        }
        if old.ends_with(char::is_whitespace) {
            end = text.len() - text[end..].trim_start_matches(space).len();
            end += usize::from(text[end..].starts_with('\n'));
        }
        let whole = text[..start].trim().is_empty() && text[end..].trim().is_empty();
        if whole && level > 1 {
            (start, end) = (0, text.len());
        }
        // A line given without its newline, replaced by lines ending in one:
        // the file's own newline follows, so new's would leave a blank line.
        let new = match new.strip_suffix('\n') {
            Some(cut) if !old.ends_with(char::is_whitespace) && text[end..].starts_with('\n') => {
                cut
            }
            _ => new,
        };
        let edited = format!("{}{new}{}", &text[..start], &text[end..]);
        let first = line(start);
        let last = first
            + edited[start..start + new.len()]
                .trim_end_matches('\n')
                .matches('\n')
                .count();
        let mut answer = match (new.is_empty(), first == last) {
            (true, _) => format!("Removed text at line {first} of {path}; it now reads:"),
            (false, true) => format!("Replaced line {first} of {path}; it now reads:"),
            (false, false) => format!("Replaced lines {first} to {last} of {path}; they now read:"),
        };
        answer = format!("{answer}\n{}", shown(&edited, first, last));
        let how = if whole {
            "old was the whole file: it was replaced; next time, give only the lines that change."
        } else {
            HOW[level as usize - 1]
        };
        if !how.is_empty() {
            answer = format!("{answer}\n{how}");
        }
        return Ok((edited, answer));
    }
    Err(format!("old is not in the file. {}", mismatch(text, old)))
}

/// Lines `first` to `last` of `text`, counted from 1, as edit_file shows
/// them: each cut at 200 characters, and the middle of more than 8 left out.
fn shown(text: &str, first: usize, last: usize) -> String {
    let lines: Vec<String> = text
        .lines()
        .skip(first - 1)
        .take(last + 1 - first)
        .map(|l| match l.char_indices().nth(200) {
            Some((i, _)) => format!("{}…", &l[..i]),
            None => l.to_string(),
        })
        .collect();
    if lines.len() <= 8 {
        return lines.join("\n");
    }
    format!(
        "{}\n[… {} more lines …]\n{}",
        lines[..4].join("\n"),
        lines.len() - 6,
        lines[lines.len() - 2..].join("\n")
    )
}

/// Why `old` is not in `text`: the longest run of its lines found in a row
/// in the file, compared at the loosest level, and where that run stops.
/// The first line of `old` may be part of a file line, the others must start
/// one.
fn mismatch(text: &str, old: &str) -> String {
    let plain = |s: &str| loosen(s, 4).0.trim().to_string();
    let quote = |s: &str| {
        let s = s.trim();
        match s.char_indices().nth(120) {
            Some((i, _)) => format!("«{}…»", &s[..i]),
            None => format!("«{s}»"),
        }
    };
    let file: Vec<(&str, String)> = text.lines().map(|l| (l, plain(l))).collect();
    let want: Vec<(&str, String)> = old.lines().map(|l| (l, plain(l))).collect();
    let Some(head) = want.iter().position(|(_, p)| !p.is_empty()) else {
        return "old holds only spaces; give the text to replace.".into();
    };
    let tail = want
        .iter()
        .rposition(|(_, p)| !p.is_empty())
        .unwrap_or(head);
    let want = &want[head..=tail];
    let run = |i: usize| {
        want.iter()
            .enumerate()
            .take_while(|(j, (_, w))| {
                file.get(i + j).is_some_and(|(_, f)| match j {
                    0 => f.contains(w.as_str()),
                    _ => f.starts_with(w.as_str()),
                })
            })
            .count()
    };
    let (at, k) = (0..file.len())
        .map(|i| (i, run(i)))
        .fold(
            (0, 0),
            |best, this| if this.1 > best.1 { this } else { best },
        );
    let again = "read the file again and copy the lines to change from it.";
    if k == 0 {
        return format!(
            "Its first line, {}, is in no line of the file; {again}",
            quote(want[0].0)
        );
    }
    let matched = match k {
        1 => format!("Its first line matches the file's line {}", at + 1),
        _ => format!(
            "Its lines 1 to {k} match the file's lines {} to {}",
            at + 1,
            at + k
        ),
    };
    match (want.get(k), file.get(at + k)) {
        (Some((w, _)), Some((f, _))) => format!(
            "{matched}, then the file's line {} reads {} where old has {}; {again}",
            at + k + 1,
            quote(f),
            quote(w)
        ),
        (Some((w, _)), None) => {
            format!(
                "{matched}, then the file ends where old goes on with {}; {again}",
                quote(w)
            )
        }
        _ => format!("{matched}, but not as one piece; {again}"),
    }
}

/// The text as edit_file compares it at a level: 1 as it is, 2 without the
/// spaces at line ends, 3 nor at line starts, 4 with quotes and no-break
/// spaces folded too. With it, for each of its bytes, the byte range of `s`
/// it came from.
fn loosen(s: &str, level: u8) -> (String, Vec<(usize, usize)>) {
    let space = |c: char| c != '\n' && c.is_whitespace();
    let (mut out, mut spans) = (String::with_capacity(s.len()), Vec::with_capacity(s.len()));
    let mut at = 0;
    for line in s.split_inclusive('\n') {
        let mut from = at;
        at += line.len();
        let mut body = line.strip_suffix('\n').unwrap_or(line);
        if level >= 2 {
            body = body.trim_end_matches(space);
        }
        if level >= 3 {
            let trimmed = body.trim_start_matches(space);
            from += body.len() - trimmed.len();
            body = trimmed;
        }
        let mut i = 0;
        while let Some(c) = body[i..].chars().next() {
            let (c, n) = if level >= 4 {
                folded(&body[i..])
            } else {
                (c, c.len_utf8())
            };
            out.push(c);
            spans.extend(std::iter::repeat_n((from + i, from + i + n), c.len_utf8()));
            i += n;
        }
        if line.ends_with('\n') {
            out.push('\n');
            spans.push((at - 1, at));
        }
    }
    (out, spans)
}

/// The first character of `rest` as a model would type it, and how many
/// bytes of `rest` that takes: typographic quotes become plain ones, French
/// quotes with the spaces inside them `"`, any other space ` `.
fn folded(rest: &str) -> (char, usize) {
    let space = |c: char| c != '\n' && c.is_whitespace();
    let Some(c) = rest.chars().next() else {
        return (' ', 0);
    };
    let n = c.len_utf8();
    match c {
        '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{2032}' => ('\'', n),
        '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{2033}' | '»' => ('"', n),
        '«' => ('"', rest.len() - rest[n..].trim_start_matches(space).len()),
        c if space(c) => match rest.trim_start_matches(space).strip_prefix('»') {
            Some(after) => ('"', rest.len() - after.len()),
            None => (' ', n),
        },
        c => (c, n),
    }
}

/// What write_file returns with append: the content added at the end, on a
/// line of its own; a new file when there is none.
pub async fn append(ctx: &Ctx, path: String, content: String) -> ToolResult<String> {
    let text = match current_text(ctx, &path).await? {
        Some(mut text) => {
            if !text.is_empty() && !text.ends_with('\n') {
                text.push('\n');
            }
            text + &content
        }
        None => content,
    };
    Ok(write(ctx, path, Some(text))
        .await?
        .replacen("Replaced", "Added to", 1))
}

/// What move_file returns: from moved to to, both in one writable folder.
pub async fn move_file(ctx: &Ctx, from: String, to: String) -> ToolResult<String> {
    let source = writable_parts(ctx, &from)?;
    let target = writable_parts(ctx, &to)?;
    if source[0] != target[0] {
        return Err(format!(
            "{to}: a move stays within one folder; {} and {} are two.",
            source[0], target[0]
        ));
    }
    let c = ctx.clone();
    let (s, t) = (source.clone(), target.clone());
    blocking(move || c.tree().rename(&s[0], &s[1..], &t[1..]))
        .await?
        .map_err(|e| format!("{from}: {e}"))?;
    Ok(format!(
        "Moved {} to {}. Search finds it under its new name after the next index run.",
        source.join("/"),
        target.join("/")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_as_python() {
        assert_eq!(human(10.0), "10 B");
        assert_eq!(human(2_000_000.0), "1.9 MB");
        assert_eq!(human(4_000_000.0), "3.8 MB");
    }

    #[test]
    fn folded_without_accents() {
        assert_eq!(words_of("Factures_Énergie-2024"), "factures energie 2024");
    }

    #[test]
    fn cut_says_how_to_read_on() {
        assert_eq!(
            cut("abcdef", 0, 4),
            "abcd\n\n[characters 0-4 of 6; continue with offset=4]"
        );
        assert_eq!(cut("abcdef", 4, 4), "ef");
    }

    #[test]
    fn edit_matches_loosely_but_once() {
        let edit = |text, old, new| replace_once("N.md", text, old, new);
        assert_eq!(
            edit("a b\n", "b", "c").unwrap(),
            (
                "a c\n".into(),
                "Replaced line 1 of N.md; it now reads:\na c".into()
            )
        );
        // The whole file with a newline too many.
        let (text, how) =
            edit("# Rules\n- one\n", "# Rules\n- one\n\n", "# Rules\n- two\n").unwrap();
        assert_eq!(text, "# Rules\n- two\n");
        assert!(how.contains("whole file"));
        // One line without its newline, replaced by lines ending in one.
        let (text, _) = edit("- a\n- b\n", "- a", "- a\n- x\n").unwrap();
        assert_eq!(text, "- a\n- x\n- b\n");
        let (text, _) = edit("- a\n- b\n", "- a", "- a\n\n").unwrap();
        assert_eq!(text, "- a\n\n- b\n");
        let (text, _) = edit("- a", "- a", "- a\n").unwrap();
        assert_eq!(text, "- a\n");
        let (text, how) = edit("un  \ndeux\ntrois\n", "un\ndeux\n", "1\n2\n").unwrap();
        assert_eq!(text, "1\n2\ntrois\n");
        assert!(how.contains("line ends"));
        let (text, how) = edit("- a\n    - b\n- c\n", "\t- b\n", "  - x\n").unwrap();
        assert_eq!(text, "- a\n  - x\n- c\n");
        assert!(how.contains("starts and ends"));
        let (text, how) = edit("C\u{2019}est l\u{2019}ami.\n", "l'ami", "le pote").unwrap();
        assert_eq!(text, "C\u{2019}est le pote.\n");
        assert!(how.contains("quote"));
        let (text, _) = edit(
            "Il dit \u{AB}\u{A0}oui\u{A0}\u{BB} et part.\n",
            "\"oui\"",
            "\"non\"",
        )
        .unwrap();
        assert_eq!(text, "Il dit \"non\" et part.\n");
        assert!(
            edit("un \nun\n", "un  \n", "x")
                .unwrap_err()
                .contains("2 times, at lines 1, 2")
        );
        assert!(
            edit("a\n", "  \n", "x")
                .unwrap_err()
                .contains("only spaces")
        );
    }

    #[test]
    fn edit_answers_with_the_lines() {
        let text: String = (1..=20).map(|i| format!("l{i}\n")).collect();
        let (_, answer) = replace_once("N.md", &text, "l3\nl4\n", "a\nb\nc\n").unwrap();
        assert_eq!(
            answer,
            "Replaced lines 3 to 5 of N.md; they now read:\na\nb\nc"
        );
        let long: String = (1..=10).map(|i| format!("n{i}\n")).collect();
        let (_, answer) = replace_once("N.md", &text, "l3\n", &long).unwrap();
        assert!(answer.ends_with("n1\nn2\nn3\nn4\n[… 4 more lines …]\nn9\nn10"));
        let (_, answer) = replace_once("N.md", &text, "l3\n", "").unwrap();
        assert_eq!(answer, "Removed text at line 3 of N.md; it now reads:\nl4");
    }

    #[test]
    fn edit_says_where_old_stops() {
        let text = "# Notes\nun\ndeux\ntrois\n";
        let refused = |old| replace_once("N.md", text, old, "x").unwrap_err();
        assert!(refused("Ailleurs\n").contains("first line, «Ailleurs», is in no line"));
        let e = refused("un\ndeux\nquatre\n");
        assert!(
            e.contains("lines 1 to 2 match the file's lines 2 to 3"),
            "{e}"
        );
        assert!(
            e.contains("line 4 reads «trois» where old has «quatre»"),
            "{e}"
        );
        assert!(
            refused("trois\nquatre\n").contains("the file ends where old goes on with «quatre»")
        );
    }
}
