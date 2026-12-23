//! Asking the index unit for a run: run_index.

use chrono::{Local, TimeZone};
use serde_json::Value;

use super::{Ctx, RUN_WAIT_S, ToolResult, blocking};
use crate::{calendar, index};

const MAX_RUN_FILES: usize = 50;
/// Requests waiting for the index unit; past this, run_index says so.
const MAX_REQUESTS: usize = 20;
/// A request older than this means the index unit takes none.
const STALE_REQUEST_S: u64 = 300;
/// Between two runs of everything an agent asks for.
const FULL_RUN_GAP_MIN: i64 = 15;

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
