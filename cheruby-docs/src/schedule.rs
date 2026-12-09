//! The index schedule, run by the tool server in place of a systemd timer,
//! so the page can change it. The server cannot start a unit (no AF_UNIX):
//! at each due minute it leaves a request for each user in requests/, as
//! run_index does, and the index unit's path unit starts the run. A request
//! with no files is a full run. At the minutes set for reading scans it
//! leaves ocr-<user> instead: a full run, then the OCR pass.

use std::{sync::Arc, time::Duration};

use chrono::{NaiveDateTime, Timelike};
use serde_json::json;

use crate::{index, tools::Docs};

/// Asks for a full run of each user's index, unless a run is going: a timer
/// firing during its run did nothing either. kind is "schedule", "ocr", or
/// "now", "remote" and "scans" for the page's Run now, Run now on the remote
/// server and Read scans now, which lift the quiet hours.
pub(crate) fn ask(docs: &Docs, kind: &str, why: &str) -> Result<(), String> {
    if index::running(&docs.index_dir) {
        return Err("A run is already going.".into());
    }
    let spool = docs.index_dir.join("requests");
    let what = if kind == "ocr" || kind == "scans" {
        "index run and OCR pass"
    } else {
        "index run"
    };
    let mut failed = None;
    for user in docs.live().users.keys() {
        let (name, body) = match kind {
            "ocr" => (format!("ocr-{user}"), json!({"user": user, "ocr": true})),
            "scans" => (
                format!("ocr-{user}"),
                json!({"user": user, "ocr": true, "now": true}),
            ),
            "now" | "remote" => (
                format!("now-{user}"),
                json!({"user": user, "now": true, "remote": kind == "remote"}),
            ),
            _ => (format!("{kind}-{user}"), json!({"user": user})),
        };
        // Named .json only once whole: the path unit and the indexer look at .json files.
        let tmp = spool.join(format!(".{name}.tmp"));
        let written = std::fs::write(&tmp, body.to_string())
            .and_then(|_| std::fs::rename(&tmp, spool.join(format!("{name}.json"))));
        match written {
            Ok(()) => eprintln!("cheruby-docs: {what} asked for {user}, {why}."),
            Err(e) => {
                eprintln!("cheruby-docs: no index run asked for {user}: {e}");
                failed = Some(format!("The index takes no request: {e}"));
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

/// Whether a due minute passed since the last run of the first user's index
/// started, as a timer's Persistent= catches up. Never before a first run:
/// a fresh install waits for its schedule.
fn missed(docs: &Docs, now: NaiveDateTime) -> bool {
    let live = docs.live();
    let Some(user) = live.users.keys().next() else {
        return false;
    };
    let status = index::read_status(&docs.index_dir.join(user));
    let Some(started) = status
        .get("started")
        .and_then(|v| v.as_str())
        .and_then(|s| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").ok())
    else {
        return false;
    };
    live.settings.next(started).is_some_and(|due| due <= now)
}

/// The minute t falls in.
fn minute_of(t: NaiveDateTime) -> NaiveDateTime {
    t.with_second(0)
        .and_then(|t| t.with_nanosecond(0))
        .unwrap_or(t)
}

/// Runs until the server stops. Each wake judges every minute since the
/// last, so a busy thread or a clock stepped forward skips no due minute.
/// The settings are those of the wake: a change on the page applies from it.
pub async fn run(docs: Arc<Docs>) {
    let mut last = minute_of(chrono::Local::now().naive_local());
    if missed(&docs, last) {
        let _ = ask(&docs, "schedule", "missed while the server was stopped");
    }
    loop {
        let now = chrono::Local::now().naive_local();
        // A second into the next minute.
        let wait = 61 - u64::from(now.second().min(59));
        tokio::time::sleep(Duration::from_secs(wait)).await;
        let minute = minute_of(chrono::Local::now().naive_local());
        // A clock stepped back judges nothing until it passes the last minute again.
        if minute <= last {
            continue;
        }
        let live = docs.live();
        let settings = &live.settings;
        // Reading scans runs the index first, so it stands for a run due the same minute.
        if settings.next_ocr(last).is_some_and(|due| due <= minute) {
            let _ = ask(&docs, "ocr", "to read scans");
        } else if settings.next(last).is_some_and(|due| due <= minute) {
            let _ = ask(&docs, "schedule", "on schedule");
        }
        last = minute;
    }
}
