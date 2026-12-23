//! Transcribing a recording: transcribe_file, and the job the page's
//! Transcribe tab shares.

use super::{
    Ctx, MAX_CHARS, MAX_FETCH_BYTES, RUN_WAIT_S, ToolResult, blocking, cut, human, recording_key,
    writable_parts,
    writing::{current_text, write},
};
use crate::{
    folders::{Error, Item, Source, py_repr, suffix},
    speech,
};

/// What transcribe_file shows of a transcript it saved to a file.
const SAVED_PREVIEW: usize = 1500;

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
