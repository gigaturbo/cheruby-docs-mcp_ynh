//! Search index: each user's documents cut into passages, with their vectors.
//!
//! Run by cheruby-docs-mcp-index.service, on its timer. Settings come from
//! its root-600 env file, which holds no MCP token:
//!
//!     DOCS_FOLDERS_FILE   as for the tool server, and DOCS_NEXTCLOUD_* when a folder is in Nextcloud
//!     DOCS_INDEX_DIR      where each user's index is written
//!     DOCS_EMBED_URL      the embedding server, e.g. http://127.0.0.1:8771
//!     DOCS_EMBED_MODEL    the model's identity; when it changes, everything is redone
//!     DOCS_EMBED_NAME     the model's family (embed::passage)
//!     DOCS_SETTINGS_FILE  the quiet hours and the filters (settings::Settings):
//!                         no run in the quiet hours, and one still going stops
//!                         when they begin. A request now-<user>, left by the
//!                         page's Run now, lifts this for one run.
//!     DOCS_REMOTE_URL     optional: an OpenAI-compatible server on loopback, e.g. http://127.0.0.1:4000
//!     DOCS_REMOTE_MODEL   the model there, as that server names it
//!     DOCS_REMOTE_KEY     a key of that server allowed that model only
//!
//! The page's `embed` setting says which runs send the passages to the
//! remote server instead of the local embedding server: none (local), a
//! now-<user> request with "remote", left by the page's "Run now on the
//! remote server" (demand), or every full run (always). A run of the files
//! run_index named stays local. The vectors are stored under the local
//! model id, since search embeds queries locally: so at its first passage
//! the run embeds CHECK_PASSAGES both ways and stays local unless every
//! pair agrees to MIN_COSINE. A run with nothing to embed never wakes the
//! remote server. When it stops answering, the run goes on locally.
//!
//! Each run walks the folders and redoes only the files whose size or dates
//! changed; a moved file keeps its passages, a deleted one loses them, and so
//! do the files of a folder taken away or pointed elsewhere, and those its
//! filters now leave out. A file that cannot be read is marked failed and
//! retried once it changes; the run goes on. A Nextcloud folder is listed
//! only where its ETag changed since the last run; when Nextcloud does not
//! answer, what the index holds of it stays, and the run ends as failed.
//! Text comes from the files' own text: scans and images are marked as
//! waiting for OCR and hold no passage. Paths are stored as the tools show
//! them (Documents/...), never as real paths.
//!
//! The indexer works on <user>.work.sqlite and publishes a finished copy as
//! <user>.sqlite every ten minutes and at the end, so the tool server, which
//! only reads, never sees a write half done. Deleting the working copy makes
//! the next run start from zero; search goes on with the published one until
//! its first publish.
//!
//! <user>.status.json, for the page and the status command: when the last run started and
//! ended, how it ended, what it did, and the index's files by status.
//!
//! The requests run_index leaves in requests/ are all taken at the start. They
//! are run on their own unless Run now asked for a full run, which answers them.
//!
//! A request ocr-<user>, left at the time the page sets for reading scans,
//! adds a pass after the full run: the pages without text are sent to the
//! vision model on the remote server (ocr.rs), and each file read is indexed
//! again. The remote server is asked nothing when no page waits.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::LazyLock,
    time::Instant,
};

use rusqlite::{Connection, OpenFlags, params};
use rust_stemmers::{Algorithm, Stemmer};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::{
    calendar,
    embed::{self, EmbedError, Embedder},
    folders::{self, Error, Item, Source, TEXT_SUFFIXES, Tree, UserFolders, image_format, suffix},
    nextcloud::{Entry, Nextcloud, hex},
    ocr,
    passages::{PASSAGES_VERSION, passages, without_running_lines},
    settings,
    text::{DOCUMENT_SUFFIXES, PyTrim, document_text, html_text, pdf_pages, pdf_render},
};

const MAX_FILE_CHARS: usize = 300_000;
const MAX_FETCH_BYTES: u64 = 64_000_000;
pub const MIN_COSINE: f32 = 0.995;
/// The server refuses, is down, or holds requests back: not the
/// file's fault, so the run stops instead of marking every file failed.
const SERVER_REFUSED: &[u16] = &[401, 403, 429, 502, 503, 504];
const PUBLISH_EVERY_S: u64 = 600;

/// Names the rule of `stems` in the index's meta: a new name refills
/// `passages_stems` at the next run, without embedding anything.
pub const STEMS: &str = "fr+en 1";

/// The words of a text, lowercased, each as its French and its English stem
/// (once when the same), joined by spaces. Passages and queries go through it
/// alike, so "loyers" finds "loyer" and "invoices" "invoice".
/// `tests/trace_search.py` replays it.
pub fn stems(text: &str) -> String {
    static STEMMERS: LazyLock<(Stemmer, Stemmer)> = LazyLock::new(|| {
        (
            Stemmer::create(Algorithm::French),
            Stemmer::create(Algorithm::English),
        )
    });
    let (fr, en) = &*STEMMERS;
    let mut out = Vec::new();
    for word in text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let word = word.to_lowercase();
        let (a, b) = (fr.stem(&word).into_owned(), en.stem(&word).into_owned());
        let same = a == b;
        out.push(a);
        if !same {
            out.push(b);
        }
    }
    out.join(" ")
}

/// Embedded locally and on the remote server before a remote run. Generic text in
/// both languages and the shapes the folders hold: prose, a list, a table,
/// code, a heading line, a long paragraph.
const CHECK_PASSAGES: &[&str] = &[
    "Le conseil municipal a voté le budget de l'année prochaine après deux heures de débat.",
    "The meeting was moved to Thursday because half the team was travelling.",
    "Recette de la pâte brisée : 250 g de farine, 125 g de beurre, une pincée de sel, 5 cl d'eau.",
    "Invoice 2041: due within 30 days. Late payments incur a fee of 1.5% per month.",
    "notes.md > Courses\n- lait\n- pain\n- tomates\n- café",
    "def mean(values):\n    return sum(values) / len(values) if values else 0.0",
    "Le contrat de location prend fin le 30 juin ; le préavis est de trois mois pour le locataire.",
    "Photosynthesis converts light energy into chemical energy stored in glucose.",
    "| Mois | Électricité | Gaz |\n| janvier | 82 € | 64 € |\n| février | 77 € | 59 € |",
    "Rendez-vous chez le dentiste mardi à 14 h 30, apporter la carte vitale.",
    "The warranty covers manufacturing defects for two years from the date of purchase.",
    "rapport.pdf > Introduction > Contexte",
    "Après la tempête, les arbres tombés ont bloqué la route départementale pendant trois jours, \
     et les habitants du hameau ont dû passer par le chemin forestier pour rejoindre le village. \
     La mairie a fait venir une entreprise d'élagage, puis les services de l'État ont rouvert la voie.",
    "Abstract: we study how retrieval quality changes when passages are cut at headings rather than \
     at a fixed length, on three collections of notes, reports and scientific articles.",
    "Mot de passe Wi-Fi changé, penser à mettre à jour l'imprimante et la télévision.",
    "SELECT name, count(*) FROM orders GROUP BY name ORDER BY 2 DESC;",
    "Chapter 3. The lighthouse keeper had not seen a ship in eleven days.",
    "Attestation d'assurance habitation, valable du 1er janvier au 31 décembre.",
    "To reset the router, hold the button for ten seconds until the light blinks orange.",
    "Liste des pièces : vis M4 × 20, rondelles, écrous, clé Allen de 3 mm.",
];

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY, path TEXT UNIQUE NOT NULL, size INTEGER, mtime_ns INTEGER,
    ctime_ns INTEGER, sha256 TEXT, status TEXT, empty_pages INTEGER DEFAULT 0, error TEXT);
CREATE TABLE IF NOT EXISTS passages (
    id INTEGER PRIMARY KEY, file INTEGER NOT NULL, page INTEGER, text TEXT, vector BLOB);
CREATE INDEX IF NOT EXISTS passages_file ON passages (file);
CREATE TABLE IF NOT EXISTS nextcloud_folders (path TEXT PRIMARY KEY, listing TEXT);
CREATE VIRTUAL TABLE IF NOT EXISTS passages_fts USING fts5(
    text, content='passages', content_rowid='id', tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER IF NOT EXISTS passages_ai AFTER INSERT ON passages BEGIN
    INSERT INTO passages_fts (rowid, text) VALUES (new.id, new.text); END;
CREATE TRIGGER IF NOT EXISTS passages_ad AFTER DELETE ON passages BEGIN
    INSERT INTO passages_fts (passages_fts, rowid, text) VALUES ('delete', old.id, old.text); END;
CREATE VIRTUAL TABLE IF NOT EXISTS passages_stems USING fts5(
    text, tokenize='unicode61 remove_diacritics 2');
CREATE TRIGGER IF NOT EXISTS passages_ad_stems AFTER DELETE ON passages BEGIN
    DELETE FROM passages_stems WHERE rowid = old.id; END;
";

/// The index at path. Read-only opens never create or change it.
pub fn connect(path: &Path, read_only: bool) -> rusqlite::Result<Connection> {
    let db = if read_only {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?
    } else {
        Connection::open(path)?
    };
    db.busy_timeout(std::time::Duration::from_secs(10))?;
    if !read_only {
        db.execute_batch(SCHEMA)?;
    }
    Ok(db)
}

/// <base>.status.json, or an empty object when missing or unreadable.
pub fn read_status(base: &Path) -> Map<String, Value> {
    std::fs::read_to_string(status_path(base))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn status_path(base: &Path) -> std::path::PathBuf {
    base.with_extension("status.json")
}

/// Merge fields into <base>.status.json in one step.
fn write_status(base: &Path, fields: Value) {
    let mut status = read_status(base);
    if let Value::Object(fields) = fields {
        status.extend(fields);
    }
    let path = status_path(base);
    let tmp = path.with_extension("json.tmp");
    let written = std::fs::write(&tmp, Value::Object(status).to_string())
        .and_then(|()| std::fs::rename(&tmp, &path));
    if let Err(e) = written {
        eprintln!("{}: {e}", path.display());
    }
}

fn now() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M").to_string()
}

/// Copy the working index to <base>.sqlite in one step, stamped with the
/// time, and its files by status to the status file.
fn publish(db: &Connection, base: &Path) -> rusqlite::Result<()> {
    db.execute("INSERT OR REPLACE INTO meta VALUES ('updated', ?)", [now()])?;
    let tmp = base.with_extension("sqlite.tmp");
    db.backup(
        rusqlite::MAIN_DB,
        &tmp,
        None::<fn(rusqlite::backup::Progress)>,
    )?;
    std::fs::rename(&tmp, base.with_extension("sqlite"))
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    let mut files = Map::new();
    let mut stmt = db.prepare("SELECT status, count(*) FROM files GROUP BY status")?;
    for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
        let (status, count) = row?;
        files.insert(status, json!(count));
    }
    write_status(base, json!({"files": files}));
    Ok(())
}

fn drop_file(db: &Connection, id: i64) -> rusqlite::Result<()> {
    db.execute("DELETE FROM passages WHERE file = ?", [id])?;
    db.execute("DELETE FROM files WHERE id = ?", [id])?;
    Ok(())
}

/// The hash of a file, which is left at its start.
fn sha256(f: &mut Source) -> std::io::Result<String> {
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    f.seek(SeekFrom::Start(0))?;
    Ok(hex(&h.finalize()))
}

fn take_chars(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        Some((i, _)) => text[..i].to_string(),
        None => text.to_string(),
    }
}

type Pages = Vec<(i64, String)>;

/// [(page, text)] of a file, page 0 when it has no pages, and the numbers of its pages without text.
fn file_pages(mut f: Source, suffix: &str) -> Result<(Pages, Vec<i64>), String> {
    if suffix == ".pdf" {
        let (pages, blank): (Vec<(i64, String)>, _) =
            without_running_lines(pdf_pages(f, 1, None)?.1)
                .into_iter()
                .enumerate()
                .map(|(n, t)| (n as i64 + 1, t.py_trim().to_string()))
                .partition(|(_, t)| !t.is_empty());
        return Ok((pages, blank.into_iter().map(|(n, _)| n).collect()));
    }
    let text = if DOCUMENT_SUFFIXES.contains(&suffix) {
        take_chars(&document_text(f, suffix)?, MAX_FILE_CHARS)
    } else {
        let mut data = Vec::new();
        f.by_ref()
            .take(MAX_FILE_CHARS as u64 * 4)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&data).into_owned();
        // Indexed by their text alone; read_file still shows them as they are.
        let text = match suffix {
            ".html" | ".htm" => html_text(&text, false),
            ".xml" => html_text(&text, true),
            _ => text,
        };
        take_chars(&text, MAX_FILE_CHARS)
    };
    Ok((
        if text.py_trim().is_empty() {
            vec![]
        } else {
            vec![(0, text)]
        },
        vec![],
    ))
}

/// Why a file was not done. Only `Embed` and `Db` can stop the run.
enum FileError {
    Embed(EmbedError),
    Nextcloud(String),
    File(String),
    Db(rusqlite::Error),
}

impl From<rusqlite::Error> for FileError {
    fn from(e: rusqlite::Error) -> Self {
        FileError::Db(e)
    }
}

impl From<Error> for FileError {
    fn from(e: Error) -> Self {
        match e {
            Error::Nextcloud { message, .. } => FileError::Nextcloud(message),
            Error::User(m) => FileError::File(format!("ValueError: {m}")),
            Error::NotFound => FileError::File("FileNotFoundError: not found.".into()),
            Error::Io(e) => FileError::File(format!("OSError: {}", folders::io_message(&e))),
        }
    }
}

/// Why a run stopped for a user: the embedding server, or anything else.
pub enum RunError {
    Embed(EmbedError),
    Other(String),
}

impl From<rusqlite::Error> for RunError {
    fn from(e: rusqlite::Error) -> Self {
        RunError::Other(format!("sqlite: {e}"))
    }
}

/// The remote server, for one run. Asked only once the
/// run has passages to embed, so a run with nothing new never wakes it.
struct RemoteRun<'a> {
    remote: &'a Embedder,
    /// None until the check passages are compared; false once the run stays
    /// local.
    on: Cell<Option<bool>>,
    /// Why the run stays local, for the status file.
    note: RefCell<Option<String>>,
}

/// What a run does with one file: its outcome, the file left as it was on error.
struct Run<'a> {
    db: &'a Connection,
    /// The local embedding server.
    embedder: &'a Embedder,
    /// The remote server, when this run may embed there.
    remote_run: Option<&'a RemoteRun<'a>>,
    family: &'a str,
    /// What the vision model read of scans and images, by content and page.
    scans: Option<&'a ocr::Cache>,
}

impl Run<'_> {
    /// Whether passages go to the remote server now.
    fn on_remote(&self) -> bool {
        self.remote_run.is_some_and(|d| d.on.get() == Some(true))
    }

    /// The passages' vectors, from the remote server once its check passages
    /// agree with the local ones, else local.
    fn embed(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, EmbedError> {
        if let Some(d) = self.remote_run
            && d.on.get().is_none()
        {
            let why = match remote_check(self.embedder, d.remote, self.family)? {
                Ok(lowest) if lowest >= MIN_COSINE => None,
                Ok(lowest) => Some(format!(
                    "The remote server's vectors differ from the local ones (cosine {lowest:.4}, under {MIN_COSINE}): embedded locally."
                )),
                Err(why) => Some(why),
            };
            match &why {
                None => println!(
                    "Embedding on the remote server, {}.",
                    d.remote.model.as_deref().unwrap_or("")
                ),
                Some(why) => println!("{why}"),
            }
            d.on.set(Some(why.is_none()));
            *d.note.borrow_mut() = why;
        }
        match self.remote_run {
            Some(d) if self.on_remote() => d.remote.embed(texts),
            _ => self.embedder.embed(texts),
        }
    }

    /// Store one file's passages and vectors; returns its status.
    fn index_file(&self, item: &Item, f: Source, digest: &str) -> Result<&'static str, FileError> {
        let shown = &item.shown;
        let ext = suffix(shown);
        let title = shown.rsplit('/').next().unwrap_or(shown);
        let (mut status, mut empty, mut error, mut rows) = ("indexed", 0, None, Vec::new());
        let scanned = |page: i64| self.scans.and_then(|c| c.text(digest, page));
        let cut = |pages: Vec<(i64, String)>| -> Vec<(i64, String)> {
            pages
                .iter()
                .flat_map(|(page, whole)| passages(whole, title).into_iter().map(|t| (*page, t)))
                .collect()
        };
        if image_format(&ext).is_some() {
            match scanned(0) {
                Some(text) => {
                    rows = cut(vec![(0, text.py_trim().to_string())]);
                    status = if rows.is_empty() { "empty" } else { "indexed" };
                }
                None => status = "needs_ocr",
            }
        } else {
            // A reader's bug fails this file only; the run goes on.
            let read =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| file_pages(f, &ext)))
                    .unwrap_or_else(|_| Err("the reader stopped on this file.".into()));
            match read {
                Ok((mut pages, blank)) => {
                    // A page without text counts as empty until the vision model has read it.
                    for n in blank {
                        match scanned(n) {
                            Some(text) => pages.push((n, text.py_trim().to_string())),
                            None => empty += 1,
                        }
                    }
                    pages.retain(|(_, t)| !t.is_empty());
                    pages.sort_by_key(|(n, _)| *n);
                    rows = cut(pages);
                }
                Err(e) => {
                    status = "failed";
                    error = Some(take_chars(&format!("ValueError: {e}"), 300));
                }
            }
            if status == "indexed" && rows.is_empty() {
                status = if empty > 0 { "needs_ocr" } else { "empty" };
            }
        }
        let texts: Vec<String> = rows
            .iter()
            .map(|(_, t)| embed::passage(self.family, title, t))
            .collect();
        let vectors = if texts.is_empty() {
            vec![]
        } else {
            self.embed(&texts).map_err(FileError::Embed)?
        };
        self.db.execute(
            "INSERT INTO files (path, size, mtime_ns, ctime_ns, sha256, status, empty_pages, error) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            params![shown, item.size, item.mtime_ns, item.ctime_ns, digest, status, empty, error],
        )?;
        let id = self.db.last_insert_rowid();
        let mut insert = self
            .db
            .prepare("INSERT INTO passages (file, page, text, vector) VALUES (?, ?, ?, ?)")?;
        let mut stem = self
            .db
            .prepare("INSERT INTO passages_stems (rowid, text) VALUES (?, ?)")?;
        for ((page, text), vector) in rows.iter().zip(&vectors) {
            insert.execute(params![id, page, text, embed::to_blob(vector)])?;
            stem.execute(params![self.db.last_insert_rowid(), stems(text)])?;
        }
        Ok(status)
    }
}

/// A row of the files table, as the run compares it.
struct Known {
    id: i64,
    size: i64,
    mtime_ns: i64,
    ctime_ns: i64,
    sha256: Option<String>,
    error: Option<String>,
}

/// The columns Known::from_row reads, in order.
const KNOWN: &str = "id, size, mtime_ns, ctime_ns, sha256, error";

impl Known {
    fn from_row(r: &rusqlite::Row, at: usize) -> rusqlite::Result<Known> {
        Ok(Known {
            id: r.get(at)?,
            size: r.get::<_, Option<i64>>(at + 1)?.unwrap_or(-1),
            mtime_ns: r.get::<_, Option<i64>>(at + 2)?.unwrap_or(-1),
            ctime_ns: r.get::<_, Option<i64>>(at + 3)?.unwrap_or(-1),
            sha256: r.get(at + 4)?,
            error: r.get(at + 5)?,
        })
    }
}

/// ({shown path: Item} of every file the index can use, {folders and labels
/// Nextcloud did not list}). Hidden names, links out and what the filters
/// leave out are not used.
fn walk(tree: &mut Tree) -> (BTreeMap<String, Item>, BTreeSet<String>) {
    let mut found = BTreeMap::new();
    let mut unreachable = BTreeSet::new();
    let labels: Vec<String> = tree.roots.iter().map(|(l, _)| l.clone()).collect();
    for label in labels {
        let items = tree.item(&label, &[]).and_then(|top| match top {
            Some(top) if top.is_dir => tree.walk(&top),
            _ => Ok(vec![]),
        });
        match items {
            Ok(items) => found.extend(
                items
                    .into_iter()
                    .filter(|i| !i.is_dir && usable(&suffix(&i.shown)))
                    .map(|i| (i.shown.clone(), i)),
            ),
            Err(e) => {
                eprintln!("{label}: {e} What the index holds of it stays.");
                unreachable.insert(label);
            }
        }
    }
    for shown in &tree.unlisted {
        eprintln!("{shown}: Nextcloud did not list it. What the index holds of it stays.");
        unreachable.insert(shown.clone());
    }
    (found, unreachable)
}

fn usable(ext: &str) -> bool {
    TEXT_SUFFIXES.contains(&ext)
        || DOCUMENT_SUFFIXES.contains(&ext)
        || image_format(ext).is_some()
        || ext == ".pdf"
}

pub type Counts = BTreeMap<String, usize>;

/// Bring one user's index in line with their folders. Returns ({outcome:
/// count}, {labels Nextcloud did not list}). Stops at the quiet hours with
/// what it has done published; counts then holds "paused".
fn index_user(
    db: &Connection,
    own: &UserFolders,
    nextcloud: Option<&Nextcloud>,
    run: &Run,
    model: &str,
    base: &Path,
    quiet: &str,
) -> Result<(Counts, BTreeSet<String>), RunError> {
    let meta: HashMap<String, String> = db
        .prepare("SELECT key, value FROM meta")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    if meta.get("model").map(String::as_str) != Some(model) {
        db.execute_batch("DELETE FROM passages; DELETE FROM files;")?;
        db.execute("INSERT OR REPLACE INTO meta VALUES ('model', ?)", [model])?;
    }
    if meta.get("stems").map(String::as_str) != Some(STEMS) {
        db.execute_batch("BEGIN; DELETE FROM passages_stems;")?;
        let rows: Vec<(i64, String)> = db
            .prepare("SELECT id, coalesce(text, '') FROM passages")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        let mut insert = db.prepare("INSERT INTO passages_stems (rowid, text) VALUES (?, ?)")?;
        for (id, text) in rows {
            insert.execute(params![id, stems(&text)])?;
        }
        db.execute("INSERT OR REPLACE INTO meta VALUES ('stems', ?)", [STEMS])?;
        db.execute_batch("COMMIT")?;
    }
    let stored: BTreeMap<String, String> = meta
        .get("folders")
        .and_then(|f| serde_json::from_str(f).ok())
        .unwrap_or_default();
    let roots: BTreeMap<&str, &str> = own
        .roots
        .iter()
        .map(|(l, r)| (l.as_str(), r.as_str()))
        .collect();
    for (label, path) in &stored {
        if roots.get(label.as_str()) != Some(&path.as_str()) {
            let ids: Vec<i64> = db
                .prepare("SELECT id FROM files WHERE substr(path, 1, ?) = ?")?
                .query_map(
                    params![label.chars().count() as i64 + 1, format!("{label}/")],
                    |r| r.get(0),
                )?
                .collect::<Result<_, _>>()?;
            for id in ids {
                drop_file(db, id)?;
            }
        }
    }
    db.execute(
        "INSERT OR REPLACE INTO meta VALUES ('folders', ?)",
        [serde_json::to_string(&roots).unwrap_or_default()],
    )?;

    let mut tree = Tree::new(&own.roots, &own.rules, nextcloud);
    tree.cache = db
        .prepare("SELECT path, listing FROM nextcloud_folders")?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .filter_map(Result::ok)
        .filter_map(|(path, listing)| {
            let v: Value = serde_json::from_str(&listing).ok()?;
            let entries = v[1]
                .as_array()?
                .iter()
                .map(Entry::from_json)
                .collect::<Option<Vec<_>>>()?;
            Some((path, (v[0].as_str().unwrap_or("").to_string(), entries)))
        })
        .collect();
    let (found, mut unreachable) = walk(&mut tree);
    // What Nextcloud did not list is kept as it was, neither dropped nor taken as moved.
    let known: HashMap<String, Known> = db
        .prepare(&format!("SELECT path, {KNOWN} FROM files"))?
        .query_map([], |r| Ok((r.get::<_, String>(0)?, Known::from_row(r, 1)?)))?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .filter(|(path, _)| {
            !unreachable
                .iter()
                .any(|u| path.starts_with(&format!("{u}/")))
        })
        .collect();
    let mut gone: HashMap<String, i64> = known
        .iter()
        .filter(|(path, _)| !found.contains_key(*path))
        .filter_map(|(_, k)| k.sha256.clone().map(|s| (s, k.id)))
        .collect();
    let mut reused: HashSet<i64> = HashSet::new();
    let mut counts = Counts::new();
    let mut last_publish = Instant::now();
    for (shown, item) in &found {
        // The rest waits for the next run, which skips what this one did.
        if calendar::quiet_now(quiet) {
            counts.insert("paused".into(), 1);
            publish(db, base)?;
            return Ok((counts, unreachable));
        }
        let outcome = step(
            db,
            &tree,
            run,
            item,
            known.get(shown),
            &mut gone,
            &mut reused,
            &mut unreachable,
        )?;
        *counts.entry(outcome.into()).or_default() += 1;
        if last_publish.elapsed().as_secs() > PUBLISH_EVERY_S {
            publish(db, base)?;
            last_publish = Instant::now();
        }
    }
    for (path, row) in &known {
        if !found.contains_key(path) && !reused.contains(&row.id) {
            drop_file(db, row.id)?;
            *counts.entry("dropped".into()).or_default() += 1;
        }
    }
    // The listings of this run only, so a folder gone or filtered out is not kept.
    if unreachable.is_empty() {
        db.execute("DELETE FROM nextcloud_folders", [])?;
    }
    for (path, (etag, entries)) in &tree.listed {
        let listing = json!([etag, entries.iter().map(Entry::to_json).collect::<Vec<_>>()]);
        db.execute(
            "INSERT OR REPLACE INTO nextcloud_folders VALUES (?, ?)",
            params![path, listing.to_string()],
        )?;
    }
    publish(db, base)?;
    Ok((counts, unreachable))
}

/// One file in its own transaction: its outcome, or why the run stops. A
/// file Nextcloud did not send is kept as it was, its label noted unreachable.
#[allow(clippy::too_many_arguments)]
fn step(
    db: &Connection,
    tree: &Tree,
    run: &Run,
    item: &Item,
    row: Option<&Known>,
    gone: &mut HashMap<String, i64>,
    reused: &mut HashSet<i64>,
    unreachable: &mut BTreeSet<String>,
) -> Result<&'static str, RunError> {
    db.execute_batch("BEGIN")?;
    let outcome = match one_file(db, tree, run, item, row, gone, reused) {
        Ok(outcome) => outcome,
        Err(FileError::Embed(EmbedError::Status(code)))
            if !SERVER_REFUSED.contains(&code) && !run.on_remote() =>
        {
            failed(db, item, row, &EmbedError::Status(code).to_string())?
        }
        Err(FileError::Embed(e @ EmbedError::Shape(_))) => failed(db, item, row, &e.to_string())?,
        Err(FileError::Embed(e)) => return Err(RunError::Embed(e)),
        Err(FileError::Db(e)) => return Err(e.into()),
        Err(FileError::Nextcloud(message)) => {
            // Not the file's fault: kept as it was, and tried again next run.
            db.execute_batch("ROLLBACK; BEGIN")?;
            eprintln!("{}: {message}", item.shown);
            unreachable.insert(item.shown.split('/').next().unwrap_or("").to_string());
            "skipped"
        }
        Err(FileError::File(message)) => failed(db, item, row, &message)?,
    };
    db.execute_batch("COMMIT")?;
    Ok(outcome)
}

/// Bring the named files of one user's index in line with their folders,
/// nothing else, for the tools' run_index. None when the index is for
/// another model or other folders: then only a full run will do.
fn index_files(
    db: &Connection,
    own: &UserFolders,
    nextcloud: Option<&Nextcloud>,
    run: &Run,
    model: &str,
    base: &Path,
    paths: &BTreeSet<String>,
) -> Result<Option<(Counts, BTreeSet<String>)>, RunError> {
    let meta: HashMap<String, String> = db
        .prepare("SELECT key, value FROM meta")?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<_, _>>()?;
    let roots: BTreeMap<&str, &str> = own
        .roots
        .iter()
        .map(|(l, r)| (l.as_str(), r.as_str()))
        .collect();
    if meta.get("model").map(String::as_str) != Some(model)
        || meta.get("folders") != Some(&serde_json::to_string(&roots).unwrap_or_default())
    {
        return Ok(None);
    }
    let tree = Tree::new(&own.roots, &own.rules, nextcloud);
    let mut counts = Counts::new();
    let mut unreachable = BTreeSet::new();
    for shown in paths {
        // Checked again here: the request file is only as good as what wrote it.
        let parts: Vec<String> = shown.split('/').map(String::from).collect();
        let fits = parts.len() > 1
            && roots.contains_key(parts[0].as_str())
            && !parts
                .iter()
                .any(|p| p.is_empty() || p == ".." || folders::hidden(p));
        let item = match fits.then(|| tree.item(&parts[0], &parts[1..])) {
            Some(Ok(Some(item))) if !item.is_dir && usable(&suffix(&item.shown)) => item,
            Some(Err(Error::Nextcloud { message, .. })) => {
                eprintln!("{shown}: {message}");
                unreachable.insert(parts[0].clone());
                *counts.entry("skipped".into()).or_default() += 1;
                continue;
            }
            _ => {
                *counts.entry("not found".into()).or_default() += 1;
                continue;
            }
        };
        let row = db
            .query_row(
                &format!("SELECT {KNOWN} FROM files WHERE path = ?"),
                [shown],
                |r| Known::from_row(r, 0),
            )
            .ok();
        let outcome = step(
            db,
            &tree,
            run,
            &item,
            row.as_ref(),
            &mut HashMap::new(),
            &mut HashSet::new(),
            &mut unreachable,
        )?;
        *counts.entry(outcome.into()).or_default() += 1;
    }
    publish(db, base)?;
    Ok(Some((counts, unreachable)))
}

/// One user's scans and images read on the remote server, after a full run: the
/// pages without text the vision model has not read. A file is indexed
/// again whenever the cache holds text its index lacks, read now or before
/// (a copy of a file read, a run stopped mid-file). The status file's "ocr"
/// entry: pages read and failed, pages still waiting, and why the pass
/// stopped early.
fn read_scans(
    db: &Connection,
    tree: &Tree,
    run: &Run,
    reader: Option<&ocr::Reader>,
    base: &Path,
    quiet: &str,
    deadline: Instant,
) -> Result<Value, RunError> {
    let cache = run.scans.ok_or(RunError::Other("no OCR cache.".into()))?;
    let waiting: Vec<(i64, String, String, String, i64)> = db
        .prepare(
            "SELECT id, path, sha256, status, empty_pages FROM files WHERE sha256 IS NOT NULL \
             AND (status = 'needs_ocr' OR empty_pages > 0) ORDER BY path",
        )?
        .query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<Result<_, _>>()?;
    let model = reader.map_or("", |r| r.model.as_str());
    let halt = |done: usize| -> Option<String> {
        if done >= ocr::MAX_PAGES {
            Some(format!(
                "{} pages at most a pass: the rest wait.",
                ocr::MAX_PAGES
            ))
        } else if calendar::quiet_now(quiet) {
            Some(format!("paused for the quiet hours {quiet}."))
        } else if Instant::now() >= deadline {
            Some("the run's time is up: the rest wait.".into())
        } else {
            None
        }
    };
    let (mut read, mut failed, mut large) = (0, 0, 0);
    let mut note: Option<String> = None;
    let mut unreachable = BTreeSet::new();
    for (id, shown, digest, status, empty) in waiting {
        note = halt(read + failed);
        if note.is_some() {
            break;
        }
        let ext = suffix(&shown);
        let image = image_format(&ext).is_some();
        // An image with nothing to read or to index is not opened.
        if image
            && !cache.pending(&digest, 0, model)
            && !(status == "needs_ocr" && cache.text(&digest, 0).is_some())
        {
            continue;
        }
        let parts: Vec<String> = shown.split('/').map(String::from).collect();
        let Ok(Some(item)) = tree.item(&parts[0], &parts[1..]) else {
            continue;
        };
        if item.size > MAX_FETCH_BYTES as i64 {
            large += 1;
            continue;
        }
        // Read once: hashed, then drawn. A file changed since the run waits for the next.
        let mut data = Vec::new();
        let opened = tree
            .open(&item, MAX_FETCH_BYTES)
            .map(|f| f.take(MAX_FETCH_BYTES).read_to_end(&mut data));
        if !matches!(opened, Ok(Ok(_))) || hex(&Sha256::digest(&data)) != digest {
            continue;
        }
        let data: std::sync::Arc<[u8]> = data.into();
        let blank = if image {
            vec![0]
        } else {
            let fetched = Source::Fetched(std::io::Cursor::new(data.to_vec()));
            match std::panic::catch_unwind(|| file_pages(fetched, &ext)) {
                Ok(Ok((_, blank))) => blank,
                _ => continue,
            }
        };
        let unread = blank
            .iter()
            .filter(|&&n| cache.text(&digest, n).is_none())
            .count() as i64;
        let stale = if image {
            status == "needs_ocr" && unread == 0
        } else {
            empty > unread
        };
        let mut pages: Vec<i64> = blank
            .into_iter()
            .filter(|&n| n <= ocr::MAX_FILE_PAGES && cache.pending(&digest, n, model))
            .collect();
        pages.truncate(ocr::MAX_PAGES - read - failed);
        if !pages.is_empty() && reader.is_none() {
            note = Some("No OCR model or key is saved in the panel: nothing was read.".into());
        }
        let mut kept = false;
        for n in pages.into_iter().filter(|_| reader.is_some()) {
            note = halt(read + failed);
            if note.is_some() {
                break;
            }
            // One page drawn at a time; a reader's bug fails that page only.
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if image {
                    ocr::image_picture(&data)
                } else {
                    pdf_render(std::io::Cursor::new(data.clone()), n, ocr::SIDE as i32)
                }
            }))
            .unwrap_or_else(|_| Err("the reader stopped on this page.".into()));
            let answer = match (drawn, reader) {
                (Ok(picture), Some(reader)) => reader.read_page(&picture),
                (Err(e), _) => Err(ocr::Failure::Page(e)),
                (Ok(_), None) => break,
            };
            match answer {
                Ok(text) => {
                    cache.keep(&digest, n, model, &Ok(text))?;
                    read += 1;
                }
                Err(ocr::Failure::Page(e) | ocr::Failure::Loop(e)) => {
                    eprintln!("{shown}, page {n}: {e}");
                    cache.keep(&digest, n, model, &Err(e))?;
                    failed += 1;
                }
                Err(ocr::Failure::Stop(e)) => {
                    note = Some(e);
                    break;
                }
            }
            kept = true;
        }
        if kept || stale {
            // Dates no file has and no hash: one_file reads it again, and its old
            // row goes in the same transaction as the new one comes.
            let row = Known {
                id,
                size: -1,
                mtime_ns: -1,
                ctime_ns: -1,
                sha256: None,
                error: None,
            };
            step(
                db,
                tree,
                run,
                &item,
                Some(&row),
                &mut HashMap::new(),
                &mut HashSet::new(),
                &mut unreachable,
            )?;
        }
        if note.is_some() {
            break;
        }
    }
    if note.is_none() && large > 0 {
        note = Some(format!(
            "{large} file(s) over {} MB are not read.",
            MAX_FETCH_BYTES / 1_000_000
        ));
    }
    if note.is_none() && !unreachable.is_empty() {
        note = Some("Nextcloud did not send some files: they are indexed at the next run.".into());
    }
    let still: i64 = db.query_row(
        "SELECT coalesce(sum(CASE WHEN empty_pages > 0 THEN empty_pages ELSE 1 END), 0) \
         FROM files WHERE status = 'needs_ocr' OR empty_pages > 0",
        [],
        |r| r.get(0),
    )?;
    publish(db, base)?;
    Ok(
        json!({"ended": now(), "model": reader.map(|r| r.model.as_str()), "read": read, "failed": failed,
              "waiting": still, "note": note}),
    )
}

/// What the tools asked for since the last run: users to index whole, and
/// files of others. Every request is taken, even one that cannot be read,
/// so the path unit is not started again for it.
#[derive(Default)]
struct Requests {
    all: BTreeSet<String>,
    files: BTreeMap<String, BTreeSet<String>>,
    /// {request name: its user}, to say each one how it went.
    names: BTreeMap<String, String>,
    /// Users whose scans are read after their run.
    ocr: BTreeSet<String>,
    /// Some when the page's Run now asked, true for the remote server.
    now: Option<bool>,
}

/// Locked by a run from start to end, so the page can tell one is going:
/// the server cannot ask systemd.
const RUN_LOCK: &str = "run.lock";
/// Left by a run the schedule or Run now started: the success ping's
/// drop-in needs it, so a run an agent asked for keeps no check green.
const SUCCESS_PING: &str = "success-ping";

/// Whether an index run holds RUN_LOCK now.
pub fn running(index_dir: &Path) -> bool {
    use nix::fcntl::{Flock, FlockArg};
    let Ok(file) = std::fs::File::open(index_dir.join(RUN_LOCK)) else {
        return false;
    };
    Flock::lock(file, FlockArg::LockSharedNonblock).is_err()
}

/// The requests in <index dir>/requests, deleted as they are read; None when there are none.
fn claim_requests(index_dir: &Path) -> Option<Requests> {
    let mut out: Option<Requests> = None;
    for entry in std::fs::read_dir(index_dir.join("requests"))
        .ok()?
        .flatten()
    {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let data = std::fs::read(&path).unwrap_or_default();
        if let Err(e) = std::fs::remove_file(&path) {
            eprintln!("{}: {e}", path.display());
        }
        let wanted = out.get_or_insert_default();
        let Ok(request) = serde_json::from_slice::<Value>(&data) else {
            continue;
        };
        let user = request["user"].as_str().unwrap_or("").to_string();
        let name = path
            .file_stem()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        wanted.names.insert(name, user.clone());
        if request["ocr"] == json!(true) {
            wanted.ocr.insert(user.clone());
        }
        if request["now"] == json!(true) {
            wanted.now = Some(wanted.now == Some(true) || request["remote"] == json!(true));
        }
        match request["files"].as_array() {
            Some(files) if !files.is_empty() => wanted
                .files
                .entry(user)
                .or_default()
                .extend(files.iter().filter_map(Value::as_str).map(String::from)),
            _ => {
                wanted.all.insert(user);
            }
        }
    }
    out
}

/// Kept as failed with its dates, so it is retried once it changes.
fn failed(
    db: &Connection,
    item: &Item,
    row: Option<&Known>,
    message: &str,
) -> rusqlite::Result<&'static str> {
    db.execute_batch("ROLLBACK; BEGIN")?;
    if let Some(row) = row {
        drop_file(db, row.id)?;
    }
    db.execute(
        "INSERT INTO files (path, size, mtime_ns, ctime_ns, status, error) VALUES (?, ?, ?, ?, 'failed', ?)",
        params![item.shown, item.size, item.mtime_ns, item.ctime_ns, take_chars(message, 300)],
    )?;
    Ok("failed")
}

fn one_file(
    db: &Connection,
    tree: &Tree,
    run: &Run,
    item: &Item,
    row: Option<&Known>,
    gone: &mut HashMap<String, i64>,
    reused: &mut HashSet<i64>,
) -> Result<&'static str, FileError> {
    // A file failed by the embedding server, not by its content, is tried again.
    if let Some(row) = row
        && (row.size, row.mtime_ns, row.ctime_ns) == (item.size, item.mtime_ns, item.ctime_ns)
        && !row
            .error
            .as_deref()
            .unwrap_or("")
            .starts_with("HTTPStatusError")
    {
        return Ok("unchanged");
    }
    let mut f = tree.open(item, MAX_FETCH_BYTES)?;
    let digest = sha256(&mut f)
        .map_err(|e| FileError::File(format!("OSError: {}", folders::io_message(&e))))?;
    let moved = if row.is_none() {
        gone.remove(&digest)
    } else {
        None
    };
    if let Some(id) = moved {
        reused.insert(id);
    }
    let same = row.is_some_and(|r| r.sha256.as_deref() == Some(digest.as_str()));
    if moved.is_some() || same {
        let id = moved.or(row.map(|r| r.id)).unwrap_or_default();
        db.execute(
            "UPDATE files SET path = ?, size = ?, mtime_ns = ?, ctime_ns = ? WHERE id = ?",
            params![item.shown, item.size, item.mtime_ns, item.ctime_ns, id],
        )?;
        return Ok(if moved.is_some() {
            "moved"
        } else {
            "unchanged"
        });
    }
    if let Some(row) = row {
        drop_file(db, row.id)?;
    }
    run.index_file(item, f, &digest)
}

/// The lowest cosine between the local and the remote server's vectors of the
/// check passages, or why the remote server gave none. A local error is the run's.
pub fn remote_check(
    local: &Embedder,
    remote: &Embedder,
    family: &str,
) -> Result<Result<f32, String>, EmbedError> {
    let texts: Vec<String> = CHECK_PASSAGES
        .iter()
        .map(|t| embed::passage(family, "check.md", t))
        .collect();
    let here = local.embed(&texts)?;
    Ok(match remote.embed(&texts) {
        Ok(there)
            if there.len() == here.len()
                && there.first().map(Vec::len) == here.first().map(Vec::len) =>
        {
            Ok(here
                .iter()
                .zip(&there)
                .map(|(a, b)| embed::dot(a, b))
                .fold(f32::INFINITY, f32::min))
        }
        Ok(_) => Err(
            "The remote server's vectors are not the size of the local ones: embedded locally."
                .into(),
        ),
        Err(EmbedError::Status(code)) => Err(format!(
            "The remote server answered {code} to the check passages: embedded locally."
        )),
        Err(e) => {
            let kind = match e {
                EmbedError::Transport(_) => "TransportError",
                _ => "ValueError",
            };
            Err(format!(
                "The remote server did not embed the check passages ({kind}): embedded locally."
            ))
        }
    })
}

/// The run's settings, from the environment.
pub struct Settings {
    pub index_dir: std::path::PathBuf,
    pub folders_file: String,
    pub embed_url: String,
    pub embed_model: String,
    pub family: String,
    pub remote_url: String,
    pub remote_model: String,
    pub remote_key: String,
    pub ocr_model: String,
    pub ocr_key: String,
}

impl Settings {
    pub fn from_env() -> Result<Self, String> {
        let var = |k: &str| std::env::var(k).unwrap_or_default();
        let need = |k: &str| std::env::var(k).map_err(|_| format!("{k} is not set."));
        let family = var("DOCS_EMBED_NAME");
        if embed::query_prefix(&family).is_none() {
            return Err(format!(
                "DOCS_EMBED_NAME: no model family {}.",
                folders::py_repr(&family)
            ));
        }
        Ok(Settings {
            index_dir: need("DOCS_INDEX_DIR")?.into(),
            folders_file: need("DOCS_FOLDERS_FILE")?,
            embed_url: need("DOCS_EMBED_URL")?,
            embed_model: need("DOCS_EMBED_MODEL")?,
            family,
            remote_url: Some(var("DOCS_REMOTE_URL"))
                .filter(|u| !u.is_empty())
                .unwrap_or_else(|| "http://127.0.0.1:4000".into()),
            remote_model: var("DOCS_REMOTE_MODEL"),
            remote_key: var("DOCS_REMOTE_KEY"),
            ocr_model: var("DOCS_OCR_MODEL"),
            ocr_key: var("DOCS_OCR_KEY"),
        })
    }

    pub fn remote(&self) -> Embedder {
        Embedder::remote(&self.remote_url, &self.remote_model, &self.remote_key)
    }
}

/// Requests answered, kept in each user's status file for run_index to read.
const ANSWERS_KEPT: usize = 100;

/// One index run for every user, or for those the tools asked for. An error
/// is the run's failure, said once. Every request taken is answered in its
/// user's status file, run or not.
pub fn main(s: &Settings) -> Result<(), String> {
    // Held until the run returns. Blocking: the page holds it only for a
    // moment. A lock that fails only blinds the page.
    let _lock = std::fs::File::create(s.index_dir.join(RUN_LOCK))
        .ok()
        .and_then(|f| nix::fcntl::Flock::lock(f, nix::fcntl::FlockArg::LockExclusive).ok());
    // A bad file fails the run in run_all, after the requests are taken:
    // one left behind would start the run again and again.
    let saved = settings::Settings::from_env();
    // Taken in any case, quiet hours included: the path unit starts again while any is left.
    let requests = claim_requests(&s.index_dir);
    // Run now lifts the quiet hours for this run.
    let wanted = requests
        .as_ref()
        .and_then(|r| r.now)
        .map(|remote| if remote { "remote" } else { "" });
    let mut quiet = saved.as_ref().map(|v| v.quiet.clone()).unwrap_or_default();
    if wanted.is_some() {
        quiet.clear();
    }
    let marker = s.index_dir.join(SUCCESS_PING);
    let scheduled = requests.as_ref().is_some_and(|r| {
        r.names
            .keys()
            .any(|n| n.starts_with("schedule-") || n.starts_with("ocr-"))
    });
    if wanted.is_some() || scheduled {
        let _ = std::fs::File::create(&marker);
    } else {
        let _ = std::fs::remove_file(&marker);
    }
    // Run now makes it a full run, which answers the requests too.
    let tools = wanted.is_none();
    let begun = std::time::SystemTime::now();
    let result = run_all(
        s,
        &saved,
        &quiet,
        wanted,
        requests.as_ref().filter(|_| tools),
        requests.as_ref().map(|r| &r.ocr),
    );
    // A run that failed before a user's first status write says so there,
    // or the page would show the run before as the last one.
    if let Err(e) = &result {
        let mut users: BTreeSet<String> = std::fs::read_dir(&s.index_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".status.json").map(String::from)
            })
            .collect();
        users.extend(requests.iter().flat_map(|r| r.names.values().cloned()));
        for user in users {
            if user.is_empty() || user.contains('/') || user.starts_with('.') {
                continue;
            }
            let base = s.index_dir.join(&user);
            let fresh = std::fs::metadata(status_path(&base))
                .and_then(|m| m.modified())
                .is_ok_and(|t| t >= begun);
            if !fresh {
                write_status(
                    &base,
                    json!({"started": now(), "ended": now(), "result": "failed", "run": {},
                           "error": take_chars(e, 300)}),
                );
            }
        }
    }
    if let Some(requests) = &requests {
        let answer = match &result {
            Ok(None) => "done".to_string(),
            Ok(Some(why)) => why.clone(),
            Err(e) => format!("the run failed: {e}"),
        };
        for (name, user) in &requests.names {
            if user.is_empty() || user.contains('/') || user.starts_with('.') {
                continue;
            }
            let base = s.index_dir.join(user);
            let mut answered = read_status(&base)
                .get("answered")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            answered.insert(name.clone(), json!(answer));
            let oldest: Vec<String> = answered
                .keys()
                .take(answered.len().saturating_sub(ANSWERS_KEPT))
                .cloned()
                .collect();
            for key in oldest {
                answered.shift_remove(&key);
            }
            write_status(&base, json!({"answered": answered}));
        }
    }
    result.map(|_| ())
}

/// The run itself: None when it ran, or why it did not.
fn run_all(
    s: &Settings,
    saved: &Result<settings::Settings, String>,
    quiet: &str,
    wanted: Option<&str>,
    requests: Option<&Requests>,
    // Taken apart from requests: a Run now drops those but not the scans.
    ocr: Option<&BTreeSet<String>>,
) -> Result<Option<String>, String> {
    let users = folders::load_folders(&s.folders_file, saved.as_ref().map_err(Clone::clone)?)?;
    let nextcloud = Nextcloud::from_env()?;
    needs_nextcloud(&users, nextcloud.as_ref())?;
    // A password refused before is not tried again: each try counts against loopback.
    if let Some(nc) = &nextcloud
        && users.keys().any(|u| {
            read_status(&s.index_dir.join(u)).get("nextcloud_refused") == Some(&json!(nc.mark))
        })
    {
        nc.refused.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    if calendar::quiet_now(quiet) {
        // A timer catching up after a stop: the next run outside them will do.
        println!("quiet hours {quiet}: no run now.");
        return Ok(Some(format!("no run in the quiet hours, {quiet}.")));
    }
    let model = format!("{}/passages-{PASSAGES_VERSION}", s.embed_model);
    let local = Embedder::local(&s.embed_url);
    let remote = s.remote();
    let started = Instant::now();
    // None until a model and a key are saved.
    let turn = saved.as_ref().is_ok_and(|v| v.ocr_turn);
    let reader = (!s.ocr_model.is_empty() && !s.ocr_key.is_empty())
        .then(|| ocr::Reader::new(&s.remote_url, &s.ocr_model, &s.ocr_key, turn));
    if !local.wait_ready() {
        return Err("the embedding server does not answer.".into());
    }
    // Run now on the remote server, or every full run when the page says always.
    let engine = saved.as_ref().map(|v| v.embed.as_str()).unwrap_or("demand");
    let asked = wanted == Some("remote");
    let mut note: Option<String> = None;
    let mut remote_run = None;
    if engine == "local" && asked {
        note = Some("The page keeps embedding locally.".into());
    } else if engine == "always" || asked {
        if s.remote_key.is_empty() || s.remote_model.is_empty() {
            note = Some("No remote key or model is saved in the panel: embedded locally.".into());
        } else {
            remote_run = Some(RemoteRun {
                remote: &remote,
                on: Cell::new(None),
                note: RefCell::new(None),
            });
        }
    }
    if let Some(note) = &note {
        println!("{note}");
    }
    // Where passages go and why not the remote server, as the status file says it.
    let place = |d: Option<&RemoteRun>| match d {
        Some(d) => (d.on.get() == Some(true), d.note.borrow().clone()),
        None => (false, note.clone()),
    };
    let mut broken = Vec::new();
    for (user, own) in &users {
        // A run the tools asked for does only their users, and only their files
        // unless one asked for everything.
        let files = match requests {
            None => None,
            Some(r) if r.all.contains(user) => None,
            Some(r) => match r.files.get(user) {
                Some(files) => Some(files),
                None => continue,
            },
        };
        // A run of the files run_index named stays local: waking the remote
        // server takes longer than a few files take here.
        let mine = remote_run.as_ref().filter(|_| files.is_none());
        let base = s.index_dir.join(user);
        let db = connect(&base.with_extension("work.sqlite"), false)
            .map_err(|e| format!("{user}: {e}"))?;
        let scans = ocr::Cache::open(&base.with_extension("ocr.sqlite"))
            .map_err(|e| format!("{user}: {e}"))?;
        let (on, why) = place(mine);
        let begun = now();
        let mut fields = json!({"started": begun, "ended": null, "result": "running", "run": {}, "error": null,
                                "embedded_on": [if on { "remote" } else { "local" }], "remote_note": why});
        // run_index's gap between full runs: a run of files must not reset it.
        if files.is_none() {
            fields["full_started"] = json!(begun);
        }
        write_status(&base, fields);
        let mut result = {
            let run = Run {
                db: &db,
                embedder: &local,
                remote_run: mine,
                family: &s.family,
                scans: Some(&scans),
            };
            let asked = match files {
                Some(files) => {
                    index_files(&db, own, nextcloud.as_ref(), &run, &model, &base, files)
                }
                None => Ok(None),
            };
            match asked {
                Ok(Some(done)) => Ok(done),
                Ok(None) => index_user(&db, own, nextcloud.as_ref(), &run, &model, &base, quiet),
                Err(e) => Err(e),
            }
        };
        let (on, why) = place(mine);
        write_status(
            &base,
            json!({"embedded_on": [if on { "remote" } else { "local" }], "remote_note": why}),
        );
        if let Some(d) = mine.filter(|_| on)
            && let Err(RunError::Embed(e)) = &result
        {
            // Each file done is committed: the local run carries on from there.
            if !db.is_autocommit() {
                let _ = db.execute_batch("ROLLBACK");
            }
            let kind = match e {
                EmbedError::Transport(_) => "TransportError",
                _ => "HTTPStatusError",
            };
            let why =
                format!("The remote server stopped answering ({kind}): the run went on locally.");
            eprintln!("{user}: {why}");
            write_status(
                &base,
                json!({"embedded_on": ["remote", "local"], "remote_note": why}),
            );
            d.on.set(Some(false));
            *d.note.borrow_mut() = Some(why);
            let run = Run {
                db: &db,
                embedder: &local,
                remote_run: None,
                family: &s.family,
                scans: Some(&scans),
            };
            result = index_user(&db, own, nextcloud.as_ref(), &run, &model, &base, quiet);
        }
        // Scans are read after a full run that went to its end, embedded locally.
        let whole = matches!(&result, Ok((counts, _)) if !counts.contains_key("paused"));
        if whole && files.is_none() && ocr.is_some_and(|o| o.contains(user)) {
            let run = Run {
                db: &db,
                embedder: &local,
                remote_run: None,
                family: &s.family,
                scans: Some(&scans),
            };
            let tree = Tree::new(&own.roots, &own.rules, nextcloud.as_ref());
            match read_scans(
                &db,
                &tree,
                &run,
                reader.as_ref(),
                &base,
                quiet,
                started + ocr::RUN_UNTIL,
            ) {
                Ok(pass) => {
                    println!(
                        "{user}: OCR read {} pages, {} failed, {} waiting{}",
                        pass["read"],
                        pass["failed"],
                        pass["waiting"],
                        pass["note"]
                            .as_str()
                            .map(|n| format!(": {n}"))
                            .unwrap_or_default()
                    );
                    write_status(&base, json!({"ocr": pass}));
                }
                Err(e) => result = Err(e),
            }
        }
        match result {
            Ok((mut counts, unreachable)) => {
                let paused = counts.remove("paused").is_some();
                let said = counts
                    .iter()
                    .map(|(k, n)| format!("{n} {k}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let said = if said.is_empty() {
                    "no files".to_string()
                } else {
                    said
                };
                let pause = if paused {
                    format!(", paused for the quiet hours {quiet}")
                } else {
                    String::new()
                };
                println!("{user}: {said}{pause}");
                let refused = nextcloud
                    .as_ref()
                    .filter(|nc| nc.is_refused())
                    .map(|nc| nc.mark.clone());
                let names = unreachable.iter().cloned().collect::<Vec<_>>().join(", ");
                write_status(
                    &base,
                    json!({"ended": now(), "nextcloud_refused": refused,
                           "result": if !unreachable.is_empty() { "failed" } else if paused { "paused" } else { "done" },
                           "run": counts,
                           "error": if unreachable.is_empty() { Value::Null } else { json!(format!("Nextcloud did not list {names}.")) }}),
                );
                if !unreachable.is_empty() {
                    broken.push(user.clone());
                }
            }
            Err(RunError::Embed(EmbedError::Transport(e))) => {
                write_status(
                    &base,
                    json!({"ended": now(), "result": "failed", "error": "the embedding server stopped answering."}),
                );
                return Err(format!("the embedding server stopped answering: {e}"));
            }
            Err(e) => {
                // One user's broken index must not stop the others.
                let message = match e {
                    RunError::Embed(e) => e.to_string(),
                    RunError::Other(m) => m,
                };
                eprintln!("{user}: index failed: {message}");
                write_status(
                    &base,
                    json!({"ended": now(), "result": "failed", "error": take_chars(&message, 300)}),
                );
                broken.push(user.clone());
            }
        }
    }
    // A user taken out of the settings takes their index along.
    for entry in std::fs::read_dir(&s.index_dir)
        .map_err(|e| e.to_string())?
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_file = entry.file_type().is_ok_and(|t| t.is_file());
        if is_file
            && name != RUN_LOCK
            && name != SUCCESS_PING
            && !users.contains_key(name.split('.').next().unwrap_or(""))
        {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    if !broken.is_empty() {
        return Err(format!("index failed for {}.", broken.join(", ")));
    }
    Ok(None)
}

/// Refuses a folder in Nextcloud when no account is set.
pub fn needs_nextcloud(
    users: &BTreeMap<String, UserFolders>,
    nextcloud: Option<&Nextcloud>,
) -> Result<(), String> {
    let cloud = users
        .values()
        .flat_map(|u| &u.roots)
        .any(|(_, r)| r.starts_with(folders::NEXTCLOUD));
    if nextcloud.is_none() && cloud {
        return Err("A folder is in Nextcloud, and DOCS_NEXTCLOUD_URL is not set.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stems_join_forms_of_a_word() {
        for (a, b) in [
            ("loyers", "Loyer"),
            ("invoices", "invoice"),
            ("augmentés", "augmente"),
        ] {
            assert!(
                stems(b)
                    .split(' ')
                    .any(|s| stems(a).split(' ').any(|t| t == s)),
                "{a} {b}"
            );
        }
        assert_eq!(
            stems("l'Été 2024, café_noir"),
            stems("l été 2024 café noir")
        );
    }

    #[test]
    fn a_run_stops_when_the_quiet_hours_begin() {
        use chrono::Timelike;
        let dir = std::env::temp_dir().join(format!("cheruby-docs-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        std::fs::write(dir.join("notes/a.md"), "pain, lait").unwrap();
        let own = UserFolders {
            roots: vec![(
                "Notes".into(),
                dir.join("notes").to_string_lossy().into_owned(),
            )],
            ..Default::default()
        };
        let hour = chrono::Local::now().hour();
        let quiet = format!("{hour:02}-{:02}", (hour + 1) % 24);
        let base = dir.join("alice");
        let db = connect(&base.with_extension("work.sqlite"), false).unwrap();
        // Nothing listens there: a run that embedded anything would fail.
        let embedder = Embedder::local("http://127.0.0.1:9");
        let run = Run {
            db: &db,
            embedder: &embedder,
            remote_run: None,
            family: "embeddinggemma",
            scans: None,
        };
        let Ok((counts, _)) = index_user(&db, &own, None, &run, "m/passages-3", &base, &quiet)
        else {
            panic!("the run failed");
        };
        assert_eq!(counts, Counts::from([("paused".to_string(), 1)]));
        assert!(base.with_extension("sqlite").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_run_with_nothing_to_embed_never_asks_the_remote_server() {
        let dir = std::env::temp_dir().join(format!("cheruby-docs-quiet-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        std::fs::write(dir.join("notes/empty.md"), "").unwrap();
        let own = UserFolders {
            roots: vec![(
                "Notes".into(),
                dir.join("notes").to_string_lossy().into_owned(),
            )],
            ..Default::default()
        };
        let base = dir.join("alice");
        let db = connect(&base.with_extension("work.sqlite"), false).unwrap();
        // Nothing listens on either: a run that embedded anything would fail.
        let embedder = Embedder::local("http://127.0.0.1:9");
        let remote = Embedder::remote("http://127.0.0.1:9", "m", "k");
        let remote_run = RemoteRun {
            remote: &remote,
            on: Cell::new(None),
            note: RefCell::new(None),
        };
        let run = Run {
            db: &db,
            embedder: &embedder,
            remote_run: Some(&remote_run),
            family: "embeddinggemma",
            scans: None,
        };
        let Ok((counts, _)) = index_user(&db, &own, None, &run, "m/passages-3", &base, "") else {
            panic!("the run failed");
        };
        assert_eq!(counts, Counts::from([("empty".to_string(), 1)]));
        assert_eq!(remote_run.on.get(), None);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
