# BACKLOG

A YunoHost app that lets one user's AI agents, through any MCP client on
the server, list, find, read and then search by meaning that user's own
folders, and write only where the user allows, with the slow work sent to a
remote server only when asked.

## Categories

| Letter | Covers |
|---|---|
| `M` | The MCP tools and what they can reach |
| `D` | The README, the doc pages and what YunoHost shows |
| `P` | The packaging, the lifecycle scripts and the sandbox |

## Bugs

Nothing open.

## Features

### F-M-36 · the search queries cover the whole collection
`wip` `medium` `filed 2026-12-22`
The 17 queries of `search-quality` reach Notes, Research, Factures and one
old job folder, about 30 of 1,395 indexed files: none of the job folders
that make up most of it, housing, papers, health or the scans. One expects
`Notes/Boulangerie.md`, which no longer holds bread making, so one point of
the drop from 0.88 to 0.79 is the set, not search.
**Do:** about 40 queries across the folders, a few with exact terms (a name,
a reference number), each expecting a file that answers it today.

### F-M-37 · passages carry what their document is about
`todo` `large` `filed 2026-12-22`
A passage knows its file name and headings only, so "list of scientific
papers I authored" ranks the publications list 74th by meaning and nowhere
by keywords: its one passage is a citation.
**Do:** a sentence on each document, written on the remote server during a
remote run and kept by sha256 like the OCR text, put at the head of its
passages; measured with `tests/trace_search.py` before any rollout.
**Not now (2026-12-23):** of the 7 misses among the 88 queries (reranker
with folders), 5 are files ranked 1st to 4th by meaning that the reranker
drops to 6th to 11th, which F-M-38 aims at. Of the 2 never in the 30
candidates, "who was hired at Fika" comes 1st in French by the keyword
"recruté", so F-M-40 fits it. That leaves the publications list alone
for a large change and a full re-index; the path in the embedding only
moved it to 57th. Reopen if a larger query set shows more files lost
before the reranker.

### F-M-38 · the merged order kept beside the reranker's
`todo` `small` `filed 2026-12-22`
The reranker's order replaces the merged one, and it ranks `Lessive.md`
6th for "how to wash wool by hand" where meaning ranked it 1st; showing it
the whole passage drops it to 11th. Mixing both orders back by reciprocal
rank (`trace_search.py --keep`) brought it to 2nd to 4th but moved the
laptop invoice from 1st to 3rd to 5th: 15 of 17 either way.
**Do:** choose the weight on the larger query set of F-M-36.

### F-M-39 · keyword search matches word forms
`todo` `medium` `filed 2026-12-22`
The keyword index (`unicode61`) has no stemming, so "loyers" misses "loyer"
and "invoices" misses "invoice".
**Do:** a French and English stemmed copy of the passages and the query
(`rust-stemmers`), one index rebuild, measured on the F-M-36 set.

### F-M-40 · search_documents takes several phrasings
`todo` `small` `filed 2026-12-22`
An agent that tries again after a poor result sends a new call each time.
**Do:** accept a few queries in one call, each searched and the lists merged
by reciprocal rank before the reranker.

### F-M-41 · search reads each file's folders
`wip` `small` `filed 2026-12-22`
A passage starts with its file name alone, so the reranker cannot tell a
`post.md` among a bakery's Instagram screenshots from a note. Given the
file's folders before each candidate (`trace_search.py --path`), it ranked
67 of the 88 queries first against 65, 81 in the top 5 either way, mean
reciprocal rank 0.83 against 0.82: 11 queries up, 6 down, French ones 0.83
to 0.88. The path as EmbeddingGemma's title instead of the file name, on
a copy of the index embedded again, does not help meaning search (mean
reciprocal rank 0.83 against 0.84 at that stage) and costs the reranker's
gain when both are used (64 first, 0.81).
**Do:** put the file's folders before each candidate sent to the reranker,
at search time only: no rebuild, the passages unchanged.

## Tests

### T-M-3 · writes, moves and refusals on disk and in Nextcloud

`todo` `playtest` `filed 2026-12-13`

Due again since F-M-41, which gave the reranker each candidate's folders in `tools.rs`; the change touches search only. Last result 2026-12-18 at `7695edf`, on 0.22.1~ynh1: another source label and a multimedia folder refused at save; on disk a new file 660 in group syncthing, replaced, moved and its folder renamed, all keeping owner and mode; a .pdf, a hidden name, .., a link to a folder and a link to a file refused; a read-only folder refused, and read-only file system in the unit namespace; in Nextcloud created, replaced (versions kept), moved and renamed; a move onto a name, across folders or into itself refused; with unsaved typing in Text, write_file refused naming the Text editor (a Text session alone, without typing, no longer locks). Not seen: the file reaching a device

### T-M-5 · an agent's run_index reaches the index and nothing else

`todo` `playtest` `filed 2026-11-21`

Due again since F-M-41, which gave the reranker each candidate's folders in `tools.rs`; the change touches search only. Last result 2026-12-12 at `87a43ea`, on 0.22.0~ynh1, the path unit active: a test note written with a unique word, `run_index` of it waited behind a full local run (16:17 to 17:49, 900 indexed) and said so after 25 s, then ran that one file ("1 indexed") and search found the word; `..`, a hidden name, `.stversions` and an unknown folder refused; with no files, after the one-file run, it answered at once and checked all 972 files; a misnamed `paths` was taken as no files and refused within 15 minutes of that full run (B-M-10); in the server's namespace the index and status file read-only, `requests/` and `transcripts/` writable; `requests/` empty after each run, `NRestarts=0`. A stray empty file in `requests/` started a full run too. The test note deleted by hand

### T-M-6 · local transcription

`todo` `playtest` `filed 2026-12-13`

Due again since F-M-41, which gave the reranker each candidate's folders in `tools.rs`; the change touches search only. Last result 2026-12-18 at `67df667`, on 0.22.2~ynh1, whisper small, asked in French: a 4:40 recording in 69 s and a 16:59 one, read right with times; the tool server restarted 60 s into the 16:59 one's second part resumed it from 9:35, the lines running on across the cut (574.1 s, then 575.4 s); the first line names length, language and local; a Markdown file, a .. path and an unknown folder refused with no real path

### T-M-31 · a small model edits through the tools

`todo` `playtest` `filed 2026-12-13`

Due again since F-M-41, which gave the reranker each candidate's folders in `tools.rs`; the change touches search only. Last result 2026-12-17 at `188bb7b`, on the 0.22.0~ynh4 binary, llamacpp/gemma4-12b-qat-64k through Whoopy: 9 conversations on plain and loose copies of RULES.md, 5 in English, 4 in French with two edits, 14 edits each right first time, the loose match taken once and said; no last message claimed more than the tools showed; temporary key deleted

## Closed

- `T-M-7` done `playtest` 2026-12-18 at `67df667` · on 0.22.2~ynh1: asleep at the start, a 16:59 recording in 39 s on the remote server, the gateway's wake answering in 8 s; awake, a 10:02 one in under a minute, 14 of 16 lines within 2 s of the local transcript; a model the key does not allow (403) left a recording to the local server from 0:00, the reason on the first line; the remote server's packets dropped as a 28:49 recording's second part was sent, it went local exactly 180 s later, said so in the note, and ended with no part lost (B-M-38); the key in no journal or CLI log line
- `B-M-38` closed `medium` 2026-12-18 · a remote transcription whose server went silent mid-request waited 5 min 50 s and finished remotely: the only time limit was the client's 30 minutes. Each remote request now has 180 s, then the rest is done locally (0.22.2)
- `T-P-4` done `playtest` 2026-12-18 at `a4ea1a8` · on 0.22.1~ynh1 after a forced upgrade from the repository: every setting, settings.json and folders.json identical (settings.json 600 and the app's); list_folder the same; Syncthing's three folders offered, a mode-600 file counted; *.pdf left out hid a PDF from find_files, read_file and search_documents at once, no restart, then put back; Syncthing turned off took Documents out of list_folder, back on returned it; a save with nothing changed in the web admin said Config updated as expected with no restart, the Nextcloud password kept
- `T-P-2` done `playtest` 2026-12-18 at `9c8229a` · on 0.22.1~ynh1, nothing to autoremove: backup (1.3 MB, holding ocr.backup.sqlite and 15 transcripts), remove --purge (data folder gone), restore: the MCP token, the healthcheck settings and settings.json the same, settings.json 600 and the app's; the OCR cache back with its 832 pages and the same text length, the 15 transcripts back, both the app's; the four services active, the token answering and in no operation or CLI log; the first run (Run now on the remote server) read 1376 files, every scan from the cache, no OCR request
- `T-P-8` done `playtest` 2026-12-18 at `e1da545` · on 0.22.1~ynh1: change-url to /docs-test, then through the portal on a phone Search and Config worked there, the old path fell to the portal and its tile pointed to /docs-test; moved back to /docs, the same; neither token in the change_url operation logs or the new CLI log lines
- `T-P-6` done `playtest` 2026-12-18 at `6cbb678` · on 0.22.1~ynh1, from the page API on loopback: no timer; 6h gave 18:20 with 01-06; */30 8-20 kept, 0 3 * * * refused, never said none: the schedule is never.; a custom minute ran on schedule and pinged success; Running now during a run, Run now again said A run is already going; with quiet hours over the hour Run now ran and a start by hand logged no run now; Rebuild during a remote run stopped it, the work copy gone, search still answering, the next run indexed all 1376; the server stopped across a due minute asked for it at start (missed while the server was stopped); a run failed on a broken settings.json sent /fail, a run_index run skipped the ping; settings put back. The embedding server cannot be stopped for the failing run: the index unit Wants it and starts it again
- `T-M-4` done `playtest` 2026-12-18 at `d443275` · on 0.22.1~ynh1, a temporary key allowed only docs-embed: after Rebuild, Run now on the remote server embedded the first index in 5 min 28 s (Embedding on the remote server, Status the remote server), 1376 indexed, against 1 h 16 min for the local run after; search-quality on it 14 of 17 in the top 5, mean reciprocal rank 0.79, as on the local one; a second run after Rebuild with Whoopy stopped 20 s logged TransportError, went on locally and ended done, the one failed file as before; the key in no CLI or operation log. The remote server was awake, not asleep, at the start
- `T-M-8` done `playtest` 2026-12-18 at `160a835` · on 0.22.1~ynh1, a temporary key allowed only docs-ocr: Read scans set a few minutes ahead, the remote server asleep, logged index run and OCR pass asked; 300 pages read (the pass cap), 0 failed, Status Scans last read; waiting for OCR 368 to 48; search found an Instagram caption only its picture holds; the next pass read the last 45, the one after read nothing and sent no request; after Rebuild, a run on the remote server indexed the scans from the cache with no OCR request; the key in no CLI, operation or service log, then deleted
- `T-P-5` done `playtest` 2026-12-18 at `4bb8b86` · on 0.22.1~ynh1 after a forced upgrade: no nextcloud group; a wrong app password refused at save; a new one (occ) saved, status can be read; list_folder, read_file and find_files on a PDF another account shared into Notes; Run now found its passage, the next run 1449 unchanged with one PROPFIND on Notes; revoked, the status says Nextcloud refuses it; neither password in the 16234 new CLI log lines or the config operation logs; the saved password then put back
- `T-P-7` done `playtest` 2026-12-18 at `3bc16b2` · on 0.22.1~ynh1: `check_page.py` 0 faults on every tab at 390 and 1366 wide; through the portal on a phone, Search found the electricity bills; every label says local and remote
- `B-P-37` closed `low` 2026-12-18 · YunoHost's linter refused the `choices` of `embed_model` and `speech_model`: its panel schema allows letters, digits and `_` only in a choice's key. The keys now use `_`, install, restore and upgrade rewrite a saved name with dashes, and the offline check holds every key to the schema (0.22.1~ynh1)
- `B-M-36` closed `high` 2026-12-18 · every remote transcription answered 500 since Speaches runs in batched mode, which refuses a request with neither `vad_filter` nor `clip_timestamps`; each one waited three minutes, then ran on the local server. Each remote request now sends `vad_filter=true` (0.22.1); the live check is T-M-7
- `T-M-2` done `playtest` 2026-12-17 at `637d456` · automated as the check `search-quality`, which fails below the last accepted result; on 0.22.0~ynh4: 14 of 17 in the top 5, mean reciprocal rank 0.79, slowest 5.7 s
- `F-P-17` wontfix `medium` 2026-12-16 · the model servers loaded only when a tool needs them: they held 1.07 GB, of which the kernel had already moved 0.70 GB to swap, with 11.8 GB available; started cold they answer in 2.7 s, so the first search after an idle spell would take 6.5 s against 5.2 s from swap and 3.8 s warm. Measurements and the swap and `--no-repack` options in the kb
- `F-M-35` wontfix `medium` 2026-12-16 · Parakeet TDT 0.6B v3 as the local engine: on the Pi, 10:07 of French bakery speech took 77 s in 20 s parts (1.3 GB), 152 s in 1 min parts (2.0 GB), 175 s in 2 min parts (2.5 GB), and a single part fails (its position table stops short); whisper small took 147 s (0.67 GB), turbo 458 s (1.3 GB). Against turbo's words it differs on 15% (small 21%), but it splits "enfourner" every time, writes "pins" for "pains", keeps hesitations and gives a third of turbo's punctuation. It would also need a runtime of its own (sherpa-onnx), 20 s parts, a stand-in for language detection and segments built from its token times: too much for twice small's speed
- `F-D-1` done 2026-12-13 · first steps in `doc/POST_INSTALL.md` and a short manual in `doc/ADMIN.md`, both shown by the webadmin; the README cut to a presentation and its manual moved to `doc/` (config, folders, remote, security), the writing tools split from `mcp.md`
- `F-M-22` dropped `medium` 2026-12-13 · speaker labels in transcripts: moved to froaky-ai-server as F-V-6, since it waits on diarization in the desktop's Speaches
- `B-M-3` closed `medium` 2026-12-13 · a file once opened in Nextcloud's Text refused writes (423) for days: Text kept its lock when a session ended uncleanly. Fixed upstream in Text 9.0.3, which came with Nextcloud 35.0.4 on 2026-12-11; that upgrade's repair step released the locks with no session. On 2026-12-13 `oc_files_lock` holds no Text lock, only the manual lock of 2026-09-22 on deleted file 1718, kept; no 423 in the server's journal since 2026-11-28
- `B-P-12` closed `medium` 2026-12-13 · a restore deleted the OCR cache and the transcripts with the index (476 scans to read again on 2026-12-12); install and restore now clear the index only, and a backup carries a consistent copy of the OCR cache and the transcripts. 0.22.0~ynh2
- `F-M-32` done `medium` 2026-12-09 · the tools, page, panel, commands and docs say "local" and "remote" instead of the machines: `transcribe_file`'s `engine` takes `local` or `remote` (the old values refused), `embedded_on` answers them, the page's `embed` and `speech_engine` store `local`, rewritten from `pi` by the upgrade; `check-desktop` became `check-remote`. 0.22.0~ynh1
- `B-M-34` closed `low` 2026-12-08 · a write refused by the folder's modes said only "Permission denied", and an agent with a shell wrote the file as root instead; it now names the folder or file that blocks by its tool path, says it lacks group write (chmod g+w), sends the agent to the admin and tells it not to write another way. Nextcloud's 403 says the same without chmod. 0.21.3~ynh1
- `B-M-33` closed `medium` 2026-12-04 · the vision model looped at temperature 0 on a grid of one repeated word, a line of `=` and a page photographed sideways, until the length limit or Ollama's repeat check, and the page waited for another model for ever; such a page is now read again with `repeat_penalty` 1.15 and, unless the page's "Turn looping pages" says No, turned a quarter each way, the longest answer kept; the cache's loop failures are cleared once. 0.21.1~ynh1
- `F-M-31` done `small` 2026-12-03 · "Read scans now" on the page's Status tab: an index run then the OCR pass at once, quiet hours lifted; a Run now no longer drops the night's pass when both are asked together. 0.21.0~ynh1
- `F-P-16` done `medium` 2026-12-03 · checks declared in `tests/checks.toml` by tier, run by the git hooks and after each install, due again only when a file they cover changes; the pilot became the shared `testing` skill
- `T-P-3` done 2026-12-03 · automated as the checks `mcp-token` (read-only, after each upgrade) and `mcp-token-rotate` (disruptive, on request); the folder scope stays in `check_server.py`
- `T-P-1` done 2026-12-03 · automated as the check `sandbox`, 18 probes on the installed app; the indexer's mounts and `::1` left to `check_units.py`
- `T-M-1` done 2026-12-03 · automated as the checks `unit` (before each commit) and `offline`, `audit` (before each push)
- `B-M-11` closed `low` 2026-12-02 · a transcription's time left counts the part under way at the rate of the parts done, less its time so far, so it falls while a part decodes. Unreleased: 0.20.4
- `B-P-11` closed `low` 2026-12-02 · a run that fails before writing a user's status (a bad `settings.json`, the folders file, the embedding server down) writes it failed, with the error, so the page and the panel no longer show the run before. Unreleased: 0.20.4
- `B-M-10` closed `low` 2026-12-02 · `run_index` keeps the last full run's start apart (`full_started`), so a run of files between two requests for everything no longer lifts the 15 minutes. Unreleased: 0.20.4
- `B-M-32` closed `low` 2026-12-02 · edit_file drops new's final newline when old lacks one and the file's own follows the match, so no blank line splits a list. Unreleased: 0.20.3
- `B-M-12` closed `low` 2026-12-02 · a running transcription says where it runs, on the tool's answer and the page, and the desktop's refusal once the job has left it. Unreleased: 0.20.3

- `F-M-27` done `small` 2026-12-01 · edit_file's refusals open with "Not changed:"; not found, they say how far old's lines match and quote where they part. Unreleased: 0.20.3
- `F-M-28` done `small` 2026-12-01 · edit_file answers "Replaced lines a to b of X; they now read:" and the lines, the middle of more than 8 left out. Unreleased: 0.20.3
- `F-M-29` done `small` 2026-12-01 · find_files with no match says it looks at names only and points to search_documents with a sentence. Unreleased: 0.20.3
- `F-M-30` done `small` 2026-12-01 · search_documents adds a line asking for a sentence after a one- or two-word query, and with no result names find_files and list_folder. Unreleased: 0.20.3
- `F-P-15` done `medium` 2026-12-01 · the config panel in three tabs, Access, Index and Speech, with short texts and the desktop server's address in one place; Run now and Run now on the desktop on the page's Status tab, Rebuild kept in the panel. The author saw the three tabs on 0.20.2~ynh1; the token and refusal checks stay in T-P-3 and T-P-7 (0.20.0~ynh1)
- `B-M-26` closed `medium` 2026-12-01 · edit_file ignores spaces at line ends, then at line starts, then quote styles and no-break spaces, one match at each step; a whole-file old replaces it. Unreleased: 0.20.3 not yet published
- `F-P-12` dropped 2026-11-28 · the embedding model stays chosen in the panel: a change needs root (a download, the embedding unit, both env files), which the page cannot have
- `F-P-13` done `medium` 2026-11-28 · the page's "Embed on the desktop" sends no run, Run now on the desktop only, or every full run to the remote server; the check passages wait for a run's first passage, so a run with nothing new never wakes the desktop, and a `run_index` of a few files stays on the Pi. The "Allowed remote host" for another machine was dropped: Whoopy on loopback already reaches the desktop (0.19.0~ynh1)
- `B-P-10` closed 2026-11-28 · cargo builds into `../cheruby-docs-mcp-target` (set in `cheruby-docs/.cargo/config.toml`); the upgrade copied a 132 MB folder instead of 7.9 GB, in about a second, and took 43 s in all
- `B-M-8` wontfix 2026-11-28 · voice detection took minutes per part for one evening, then recovered on its own with no cause found and has not come back
- `B-M-9` closed 2026-11-28 · a page qwen3-vl repeats itself on no longer stops the reading of scans: Ollama's "token repeat limit" 500 fails that page alone instead of being retried as a desktop waking, and `max_tokens` 4096 ends a loop before the 300 s timeout (0.18.1~ynh1)
- `F-M-6` done `medium` 2026-11-28 · scans, the pages without text of PDFs, and images read by a vision model on the desktop through Whoopy at the time the page sets ("Read scans", 22:00 by default), after an index run, and indexed on the Pi; what is read is kept by file sha256 and page in `<user>.ocr.sqlite`, so Rebuild and a new embedding model keep it; the desktop is asked nothing when nothing waits (0.18.0~ynh1)
- `B-P-9` closed 2026-11-28 · the panel's speech model example and help, the README and the offline check name Whoopy's `froaky-speaches/` route, no longer `speaches/`, which listed Kokoro and Piper without the prefix (0.17.0~ynh2)
- `F-P-11` done `small` 2026-11-27 · `scripts/change_url` re-renders nginx with the panel token untraced: the page moves to another domain or path without a reinstall (0.17.0~ynh2)
- `F-M-25` done `small` 2026-11-27 · `list_folder` and `find_files` give each file's time beside its date, and mark a recording "(transcribing)" or "(transcribed)", so an agent sees work already going before asking again
- `F-M-24` done `small` 2026-11-27 · `edit_file` changes one exact passage of a text file, refused when found twice or not at all, and `write_file` takes `append`: an agent adding a line no longer rewrites the whole file
- `F-M-23` done `small` 2026-11-27 · `transcribe_file` takes `save_to`, a new text file in a writable folder: the transcript is saved there and only its start comes back, so a small model does not copy it through its context
- `B-P-8` closed 2026-11-27 · a speech model named without Whoopy's `speaches/` prefix got a bare "answered 403" and every recording went to the Pi; a 401 or 403 now says the key or its model was refused and names the model, without the server's body, and the panel's help names the 403
- `B-M-7` closed 2026-11-27 · asking `transcribe_file` for another engine while a recording was being transcribed started it a second time; a call now follows the job going under any engine
- `B-M-6` closed 2026-11-27 · `transcribe_file` and `run_index` waited 60 s, as long as some MCP clients allow a call, so the client gave up before the progress answer and the agent saw only a timeout; they now wait 25 s and say the task going is not an error
- `F-M-21` done `medium` 2026-11-26 · the speech engine's remote, never, on request or always, through Whoopy's `speaches/*` route (Whoopy F-W-1), which wakes the desktop; a desktop that fails leaves the rest to the Pi; `engine` on `transcribe_file` (0.15.0~ynh1, checked on 0.16.0~ynh1)
- `B-P-7` closed 2026-11-26 · the panel's example speech model was not installed on the desktop; it is now `speaches/deepdml/faster-whisper-large-v3-turbo-ct2`, and the help says to take an installed one
- `F-P-14` done `medium` 2026-11-26 · one MCP token (`DOCS_TOKEN`, `DOCS_USER`, `DOCS_TOKEN_FOLDERS`, empty opens none) for any client on the server; `whoopy_folders` moved to `mcp_folders`, `token_<user>` deleted; the panel's "MCP access" and the docs name Whoopy and LiteLLM as examples; the remote embedding and speech server named generically (0.16.0~ynh1, installed 2026-11-26)
- `B-M-5` closed 2026-11-26 · a transcript cached with one model was given after a switch to another; the key now holds the engine and its model
- `B-M-4` closed 2026-11-26 · a word whisper cut between two segments read as two ("fact ures"); a segment starting without a space is now joined to the one before
- `F-M-20` done `large` 2026-11-26 · `transcribe_file` and the page's Transcribe tab on whisper.cpp's `whisper-server` on the Pi (small by default, large-v3-turbo as the choice, Silero VAD), in 10-minute parts from a cache (0.15.0~ynh1, installed 2026-11-26)
- `F-P-9` done `medium` 2026-11-26 · a pokestyle page for the docs user behind the portal, on its own loopback port: Status and Search, then Config (F-P-10) and Transcribe (F-M-20)
- `F-P-10` done `large` 2026-11-26 · the schedule, the quiet hours and the filters on the page's Config tab, in `/var/lib/cheruby-docs-mcp/settings.json`, applied live; the tool server runs the schedule, no timer; healthchecks.io gets every failure and the success of scheduled and Run now runs; the upgrade moved the panel's values, checked (0.14.0~ynh1, installed 2026-11-26)

- `B-P-6` closed 2026-11-25 · the page answered 404 on 0.13.0~ynh1: configure's folder loop kept a local `path`, which ynh_config_add_nginx took for the app's path
- `B-P-4` closed 2026-11-25 · during a run the panel said "the schedule is never." on an hourly schedule; it now says "after this run" while the timer is on
- `B-P-3` closed 2026-11-25 · a run `run_index` started pinged healthchecks.io like a timer run, so an agent could keep the check green; such a run now pings nothing
- `F-M-19` done 2026-11-25 · `move_file` moves or renames a file or a folder within one writable folder, on disk and in Nextcloud, never replacing, never across a share, never changing what the filters keep
- `B-P-5` closed 2026-11-25 · the four units could reach every loopback service, PostgreSQL, LDAP, the YunoHost API and Redis among them, over IPv4 and `::1`
- `F-P-8` done 2026-11-25 · the README, `doc/mcp.md`, the config panel, the New token message and `token --new` say to add the server `docs` on Whoopy's status page and to change its token in Whoopy's admin page
- `F-P-7` done 2026-11-22 · `sudo cheruby-docs-mcp token [--new]` and the gateway token named `mcp_token`, as in the other MCP apps; the read and status commands pass to the binary (0.11.0~ynh2, installed 2026-11-22)
- `F-M-18` done `small` 2026-11-22 · each tool, its arguments and its limits in `doc/mcp.md`, in the layout the other MCP apps share; the README keeps a short list and the commands name the tool each mirrors; `search_documents`' `before` documented as inclusive
- `F-M-17` done `medium` 2026-11-21 · `run_index` asks the index unit through a request in `requests/` and a path unit, for some files or everything; each request answered in the status file; refused in the quiet hours, past 50 files or 20 waiting requests, for one waiting 5 minutes, and for everything within 15 minutes of the last full run (0.11.0)
- `F-P-6` done `large` 2026-11-21 · the tool server, the indexer and their commands one Rust binary, release `cheruby-docs-0.11.0`, with PDFium chromium/8076, the build pypdfium2 shipped; the same passages as the Python on 401 files; the upgrade kept the index (model, 4,833 passages, 428 files unchanged) and search answered by meaning in 3 s (0.11.0)
- `F-P-5` done `medium` 2026-11-19 · the redrawn icon set from ynh-app-icons 0ca6205: `conf/logo.png` and `doc/logo.svg` replaced, `logo_update/` deleted (0.10.1)
- `F-M-10` done `medium` 2026-11-19 · "Run now on the desktop" embeds a run through Whoopy's `ollama-embed/` route (Whoopy F-P-3) with a pasted key, after 20 check passages agree to 0.995 (0.9997 measured); a Whoopy error sends the rest of the run to the Pi; never used by the timer
- `F-P-2` done `medium` 2026-11-18 · embedding model chosen in the panel (EmbeddingGemma 300M, jina-embeddings-v5-text-nano, Qwen3-Embedding 0.6B, each Q8 or Q4), pinned by commit and sha256, prompts per family, a change downloads first and re-indexes; scored on 17 queries with the time of a full index: EmbeddingGemma Q8 16/17, MRR 0.88, 38 min (kept as default); EmbeddingGemma Q4 16/17, MRR 0.81, 36 min; jina Q8 16/17, MRR 0.85, 29 min; Qwen3 Q8 15/17, MRR 0.79, 112 min.
- `F-P-4` done `medium` 2026-11-18 · llama-server fetched as release `llama-server-b12223`, built by `build/llama-server.sh` in `.github/workflows/llama-server.yml` (debian:12, arm64, Cortex-A76 flags, no web UI) and pinned by sha256: nothing compiled at install, upgrade or restore, `libgomp1` the only apt dependency; on 162 passages the same vectors bit for bit as the Pi's native build, at the same speed (61 to 67 s both); the upgrade to 0.9.0 took 8 min, then the index was rebuilt once for the new binary, 326 indexed in 38 min.
- `F-M-15` done `medium` 2026-11-17 · PDFs read with pypdfium2, not pypdf: on 314 PDFs 4 s against 45 s, 1 failure against 2, the same text order, ligatures as letters, but 468 unreadable characters in 11 files against 280 in 9; words cut at a line end joined; a PDF's running headers and footers indexed once, a number matching only at a fixed distance from the page number (420 of 31,928 lines, 30 files, 9% at most); HTML and XML indexed by their text; NFKC left out, PDFium already gives letters. After a full rebuild (35 min, 315 indexed, 1 password-protected PDF failed): 16 of 17 in the top 5, mean reciprocal rank 0.84 against 0.88, 3.7 s a search; the Dell invoice 4th, not 1st, its page now read from the payment terms, under a 2013 computer order form
- `F-M-16` done `small` 2026-11-17 · pptx, odp, xlsx, ods, epub and eml read by `read_file` and the index, from their XML or with `email`, no new wheel, in a new `docs_text.py` with PDF and Word; slides and sheets as headings, in the document's order, notes left out, 20 MB unpacked at most. On the server, 11 odp, 7 ods, 1 pptx and 1 xlsx all read, 0.08 s at most; no epub or eml there to try
- `F-M-14` done `medium` 2026-11-17 · passages up to 900 characters, a file or section that fits kept whole, a longer one cut at its subheadings then paragraphs, each starting with `<file> > <heading>`; Word and ODT headings as `#`; `passages-2` joins the model in `meta`. On 17 queries (4 arXiv papers added in `Documents/Research`): MRR 0.88 against 0.90, 16 of 17 in the top 5 both, the answer in the top passage 6 of 9 both, passages 40% shorter; a section always cut on its own put the wool note 4th, so whole-when-it-fits was kept. Shipped on a tie, for the shorter passages
- `F-M-12` done `medium` 2026-11-16 · the fused top 30, by file name and first 300 characters, reordered by jina-reranker-v2-base-multilingual (CC-BY-NC-4.0) in its own unit, the best passage per file; bge-reranker-v2-m3 (8 of 9, 12 s) and Qwen3-Reranker-0.6B (8 of 9, 37 s) measured and set aside; the fused order kept, and said, when it fails
- `F-M-13` done `small` 2026-11-16 · `tests/eval_search.py` scores `search_documents` on a running server against a private query set, rank and time per query, top 5 count and mean reciprocal rank
- `F-P-3` done `small` 2026-11-16 · "Whoopy access" picked from the open folders, a saved label no longer open kept among the choices to be removed
- `B-M-2` closed 2026-11-16 · a revoked app password was tried again by the panel, the indexer and the server until Nextcloud held back every login from loopback; now one refusal stops the tries until a new password, and a 429 is named
- `B-P-1` closed 2026-11-16 · `RuntimeMaxSec` is ignored for a oneshot unit, so a stuck run blocked the timer; `TimeoutStartSec=6h` fails it, checked on a throwaway unit
- `B-P-2` closed 2026-11-16 · the panel said "could not be checked" for every folder on disk: `find` fails when it starts in YunoHost's root-only working folder; it now starts from `/`
- `B-M-1` closed 2026-11-16 · four music scores past the model's 2048 tokens failed for good; a refused text is now embedded by its start, and a file failed by the embedding server retried, which indexed all four
- `F-M-11` done `large` 2026-11-16 · `write_file` and `create_folder` in the folders marked writable per source, never a delete, never through a link or a hard link, never the last 2 GB; disk folders mounted read-write only when writable; receive-only Syncthing folders and the multimedia and backup shares stay read-only; the panel says what cannot be changed, Nextcloud's through its permissions
- `F-P-1` done `medium` 2026-11-16 · index schedule as presets or cron, trimmed of quiet hours (01-06 by default) at which a run also stops; Index runs in the panel with its status, Run now and Rebuild
- `F-M-9` done `large` 2026-11-11 · a Nextcloud source read over WebDAV on loopback, PROPFIND and GET only, shares included; an app password made in Nextcloud and pasted in the panel, with an optional other login for read-only shares; the indexer lists only folders whose ETag changed and keeps what Nextcloud does not list; `Notes` moved over from Local storage
- `F-M-8` done `large` 2026-11-10 · one user, Syncthing and local sources with only/skip patterns, chosen in the config panel with a readability status per folder; links judged by where they lead; the old `folders` setting migrated on upgrade
- `F-M-7` done `medium` 2026-11-10 · one Whoopy token, for a user and some of their folders, shown in the config panel with its address and a "New token" button; it searches that user's index, its folders only; no token is traced any more, so none reaches `yunohost-cli.log`
- `F-M-5` done `large` 2026-11-09 · `search_documents` by meaning and keywords on an hourly index (llama-server built on the Pi, EmbeddingGemma 300M, numpy, FTS5): 288 files indexed in 31 min, 10 of 10 test documents in the top 5; healthchecks.io pinged; the model offered through Whoopy as `embeddinggemma` (Whoopy F-P-2)
- `F-M-4` done `large` 2026-11-09 · list, find and read the author's folders through Whoopy; Claude Code and Hermes Agent each found and read a document with a key of their own
