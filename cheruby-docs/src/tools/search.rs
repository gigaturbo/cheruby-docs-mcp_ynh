//! Searching the index: search_documents, and the search behind it that the
//! page's Search tab shares.

use std::collections::BTreeMap;

use chrono::{Local, TimeZone};
use rusqlite::{functions::FunctionFlags, types::Value as Sql};
use serde_json::Value;

use super::{Ctx, ToolResult, blocking, split};
use crate::{
    embed,
    folders::{hidden, kept, py_repr},
    index,
    text::{PyTrim, py_split},
};

const MAX_RESULTS: usize = 10;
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

fn date(ns: i64) -> String {
    Local.timestamp_nanos(ns).format("%Y-%m-%d").to_string()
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
