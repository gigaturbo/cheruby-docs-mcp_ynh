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
//!
//! Search, writing, transcription and run_index have a file each in tools/.
//! What two of them share stays here, the path rules first.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, RwLock},
};

use chrono::{Local, TimeZone};
use unicode_normalization::{UnicodeNormalization, char::canonical_combining_class};

use crate::{
    folders::{
        Error, Item, TEXT_SUFFIXES, Tree, UserFolders, hidden, image_format, py_repr, suffix,
    },
    nextcloud::Nextcloud,
    settings::Settings,
    speech,
    text::{DOCUMENT_SUFFIXES, PyTrim, document_text, pdf_pages, py_split},
};

mod run_index;
mod search;
mod transcription;
mod writing;

pub use run_index::run_index;
pub use search::{search, search_documents};
pub use transcription::{Transcription, transcribe, transcribe_file};
pub use writing::{append, edit_file, move_file, write};

const MAX_LIST: usize = 300;
const MAX_FOUND: usize = 50;
const MAX_CHARS: usize = 20_000;
const MAX_PDF_PAGES: usize = 20;
const MAX_IMAGE_BYTES: u64 = 4_000_000;
pub const MAX_FETCH_BYTES: u64 = 64_000_000;
/// How long run_index and transcribe_file wait before saying how far it is:
/// well under the 60 s some MCP clients give a call (B-M-6).
const RUN_WAIT_S: u64 = 25;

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
}
