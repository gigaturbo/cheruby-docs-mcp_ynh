//! The tools that change a writable folder: write_file, create_folder,
//! edit_file and move_file.

use super::{Ctx, MAX_FETCH_BYTES, ToolResult, blocking, human, writable_parts};
use crate::folders::{Error, TEXT_SUFFIXES, suffix};

const MAX_WRITE_BYTES: usize = 2_000_000;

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
pub(super) async fn current_text(ctx: &Ctx, path: &str) -> ToolResult<Option<String>> {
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
