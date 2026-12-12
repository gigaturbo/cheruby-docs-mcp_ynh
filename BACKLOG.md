# BACKLOG

A YunoHost app that lets one user's AI agents, through any MCP client on
the server, list, find, read and then search by meaning that user's own
folders, and write only where the user allows, with the slow work sent to a
remote server only when asked.

## Categories

| Letter | Covers |
|---|---|
| `M` | The MCP tools and what they can reach |
| `P` | The packaging, the lifecycle scripts and the sandbox |

## Bugs

### B-P-12 · a restore throws away the OCR cache and the transcripts

`open` `medium` `filed 2026-12-12`

`scripts/restore` runs `docs_clear_index`, which deletes everything in the
data dir, and the backup holds only `/var/lib/$app`. So after a restore
`<user>.ocr.sqlite` and `transcripts/` are gone with the index. On
2026-12-12 (T-P-2, 0.22.0~ynh1) the first run after the restore found 476
of 971 files needing OCR again (the scans the desktop's vision model had
read), and the 30 days of transcripts were lost. The index is cheap to
rebuild (3 min on the desktop); the OCR text and the transcripts cost GPU
hours. `app remove` alone keeps the data dir, as YunoHost does without
`--purge`.

**Fix:** clear only `<user>.sqlite`, `<user>.work.sqlite` and the status
file on restore, or back up the OCR cache and the transcripts; T-P-2 then
checks both survive.

### B-M-3 · a file once opened in Nextcloud's Text refuses writes for days

`open` `medium` `filed 2026-11-25`

17 `write_file` calls into `Notes` were refused since 2026-11-18 with
"Nextcloud answered 423." Text takes a files_lock app lock on each file
opened in it and, in Text 8.0.0, keeps it when the session ends without a
clean close: 10 locks held on 2026-11-25, the oldest since 2026-09-11
(nextcloud/text#9042). Not this app's doing, and no client can write past
an app lock. The package now names the Text editor in the refusal.

**Fix:** upstream, in Text 9.0.3 (NC 35.0.4; 8.0.2 in NC 34.0.7), whose
repair step releases locks with no open session. Nextcloud 35.0.3, installed
on 2026-11-25, has Text 9.0.2, still without it. Until then, ask first, then
per file nobody has open: `occ files:lock --unlock <file id> <user>`. Close
once 35.0.4 is installed and `oc_files_lock` holds no `text` lock older than
a day.

2026-11-25: the ten Text locks released (no session for 48 minutes or
more), then a `write_file` of `INDEX.md`'s own text passed. The 423 message
was seen on it before. A manual lock of 2026-09-22 on a file since deleted
(id 1718) is kept: not Text's.

2026-11-28: 15 Text locks had come back since 2026-11-26, none with an open
session, all on files already in the trash. Released. Nextcloud plans 35.0.4
for 2026-12-10; the YunoHost package follows it.

## Features

### F-M-22 · speaker labels in transcripts

`todo` `medium` `filed 2026-11-25`

Blocked: Speaches 0.9's `/v1/audio/diarization` (pyannote community-1,
gated, a Hugging Face token) is not in froaky's image, and pyannote may not
run on the 1080 Ti.

**Do:** once it runs on the desktop, merge its speaker turns with the
transcript's segments.

## Tests

### T-P-6 · the index runs on the schedule chosen on the page

`todo` `playtest` `filed 2026-11-16`

**Last:** 2026-12-01 at `99225ce`, on 0.20.2~ynh1, from the page's API on loopback: no timer; 6h 00:20 with 01-06 and 01-07, as `status` says; `*/30 8-20` 08:00; `0 3 * * *` and 31 February refused, day-with-weekday refused, never "none"; a custom minute ran "on schedule" and pinged success; in quiet hours Run now ran and a start by hand logged "no run now"; the server stopped across a due minute asked for it at start ("missed while the server was stopped"); back to hourly, 01-06. Not run: Rebuild during a run (declined), the failure ping (B-P-11 open). Before, 2026-11-29 at `72b02d2`, on 0.19.0~ynh1: no timer; 6h gave 18:20 with 01-06 and 01-07; `*/30 8-20` 17:00; `0 3 * * *` refused, never "none", 31 February and day-with-weekday refused; a custom minute ran on schedule and pinged success; Run now showed Running now, again while running "already going"; in quiet hours Run now ran and a start by hand logged "no run now"; Rebuild during a run stopped it, the work copy gone, search still answering, the next run read every file; the server stopped across a due minute asked for the missed run at start; a run failed on a broken `settings.json` (the embedding server is pulled in by `Wants=`, so stopping it fails nothing) sent `/fail`. Back to hourly, 01-06. Found B-P-11

**Check:** the skill's T-P-6.

### T-M-4 · a first index embedded on the remote server agrees with the local one

`todo` `playtest` `filed 2026-11-19`

**Last:** 2026-11-29 at `72b02d2`, on 0.19.0~ynh1: Every run embedded a new note on the desktop (journal and Status say so); a second Run now with nothing new sent Whoopy no request; Never made "Run now on the desktop" embed here with "The page keeps embedding on this server"; back to With Run now. Rebuild then Run now on the desktop: the whole index (445 files) in 2 min 40 s; T-M-2 on it 16 of 17 in the top 5, mean reciprocal rank 0.85, the publications list still missed, as on the Pi. The key, the token and the panel token in no log. 2026-12-01 at `99225ce`, on 0.20.2~ynh1: the desktop put to sleep (`froaky suspend`, no ping), then Run now on the desktop from the page's API: Whoopy woke it and the run embedded the changed note there, done in 16 s, Status "Embedded on: the desktop", search found its word. Not run: Whoopy stopped during a run (declined, it serves other apps)

**Check:** the skill's T-M-4.

## Closed

- `T-P-2` done `playtest` 2026-12-12 at `87a43ea` · on 0.22.0~ynh1, nothing to autoremove: backup (398 kB), remove (command and units gone), restore: the MCP token fingerprint and `settings.json` the same, the app's, 600; the healthcheck settings back; no `whoopy_*` or `token_<user>`; the token lists the ten tools; neither the token nor the panel token in `yunohost-cli.log` or the 7 operation logs since; the empty index rebuilt by a run (on the desktop, 3 min). Found B-P-12: the restore cleared the OCR cache and the transcripts with the index
- `T-P-8` done `playtest` 2026-12-12 at `87a43ea` · on 0.22.0~ynh1: `change-url` to `/docs-test`: an anonymous visit went to the portal login; logged in on the phone as the docs user the page opened there, Search found the GEG electricity bill first and a Config save said "Saved"; the old `/docs/` no longer served the page (the portal); neither the panel token nor the MCP token in the operation's log or `yunohost-cli.log`; moved back to `/docs`, the tile and the permission kept, the check `portal` 4 of 4
- `T-M-5` done `playtest` 2026-12-12 at `87a43ea` · on 0.22.0~ynh1, the path unit active: a test note written with a unique word, `run_index` of it waited behind a full local run (16:17 to 17:49, 900 indexed) and said so after 25 s, then ran that one file ("1 indexed") and search found the word; `..`, a hidden name, `.stversions` and an unknown folder refused; with no files, after the one-file run, it answered at once and checked all 972 files; a misnamed `paths` was taken as no files and refused within 15 minutes of that full run (B-M-10); in the server's namespace the index and status file read-only, `requests/` and `transcripts/` writable; `requests/` empty after each run, `NRestarts=0`. A stray empty file in `requests/` started a full run too. The test note deleted by hand
- `T-M-6` done `playtest` 2026-12-12 at `87a43ea` · on 0.22.0~ynh1, whisper small: `transcribe_file` on a 4:16 Syncthing recording in about 4 min, then a 16:59 one in Nextcloud (31 MB, no Syncthing recording of 20 minutes left untranscribed) in about 12 min beside a full local index run, French, with times; the calls said how far it was, the time left fell (6 then 4 min) once a part was done, though none shows during the first part, nor after a restart until the next part ends; `systemctl restart cheruby-docs-mcp` mid-job: the next call carried on from 9:35; a `.pdf` renamed `.mp3` failed with ffmpeg's message and no real path. On the page through the portal: Transcribe from a folder (4:16, remote) and from an upload from the phone (28:49, remote), both French
- `F-M-32` done `medium` 2026-12-09 · the tools, page, panel, commands and docs say "local" and "remote" instead of the machines: `transcribe_file`'s `engine` takes `local` or `remote` (the old values refused), `embedded_on` answers them, the page's `embed` and `speech_engine` store `local`, rewritten from `pi` by the upgrade; `check-desktop` became `check-remote`. 0.22.0~ynh1
- `B-M-34` fixed `low` 2026-12-08 · a write refused by the folder's modes said only "Permission denied", and an agent with a shell wrote the file as root instead; it now names the folder or file that blocks by its tool path, says it lacks group write (chmod g+w), sends the agent to the admin and tells it not to write another way. Nextcloud's 403 says the same without chmod. 0.21.3~ynh1
- `B-M-33` fixed `medium` 2026-12-04 · the vision model looped at temperature 0 on a grid of one repeated word, a line of `=` and a page photographed sideways, until the length limit or Ollama's repeat check, and the page waited for another model for ever; such a page is now read again with `repeat_penalty` 1.15 and, unless the page's "Turn looping pages" says No, turned a quarter each way, the longest answer kept; the cache's loop failures are cleared once. 0.21.1~ynh1
- `T-P-7` done `playtest` 2026-12-05 at `d991f72` · on 0.21.2~ynh1: the live Status tab in Chromium at 1366 and 390 wide, `check_page.py` 0 faults; the Runs panel shows Index and Scans (OCR) under their own subtitles, with live data in both. Before, 2026-12-03 on 0.21.0~ynh1: Read scans now beside the two Run now, a click started the run then the OCR pass, which answered done
- `F-M-31` done `small` 2026-12-03 · "Read scans now" on the page's Status tab: an index run then the OCR pass at once, quiet hours lifted; a Run now no longer drops the night's pass when both are asked together. 0.21.0~ynh1
- `F-P-16` done `medium` 2026-12-03 · checks declared in `tests/checks.toml` by tier, run by the git hooks and after each install, due again only when a file they cover changes; the pilot became the shared `testing` skill
- `T-M-2` done `playtest` 2026-12-03 at `c9887f5` · on 0.20.4~ynh1, EmbeddingGemma: 15 of 17 in the top 5, mean reciprocal rank 0.84, 4.3 s at most, 3.5 s a search. The wool query fell to 7th: "by hand" pulls the bread notes ahead, and without it `Lessive.md` is found. The publications list still missed. The plant-shop query's expected path updated after the CV moved to `Old/Jardinerie/`
- `T-P-3` done 2026-12-03 · automated as the checks `mcp-token` (read-only, after each upgrade) and `mcp-token-rotate` (disruptive, on request); the folder scope stays in `check_server.py`
- `T-P-1` done 2026-12-03 · automated as the check `sandbox`, 18 probes on the installed app; the indexer's mounts and `::1` left to `check_units.py`
- `T-M-1` done 2026-12-03 · automated as the checks `unit` (before each commit) and `offline`, `audit` (before each push)
- `T-M-1` done `spec` 2026-12-02 at `2030a51` · `tests/check_server.py` 312 of 312 against the binary; `cargo test` 45 of 45, fmt, clippy and audit clean
- `B-M-11` fixed `low` 2026-12-02 · a transcription's time left counts the part under way at the rate of the parts done, less its time so far, so it falls while a part decodes. Unreleased: 0.20.4
- `B-P-11` fixed `low` 2026-12-02 · a run that fails before writing a user's status (a bad `settings.json`, the folders file, the embedding server down) writes it failed, with the error, so the page and the panel no longer show the run before. Unreleased: 0.20.4
- `B-M-10` fixed `low` 2026-12-02 · `run_index` keeps the last full run's start apart (`full_started`), so a run of files between two requests for everything no longer lifts the 15 minutes. Unreleased: 0.20.4
- `B-M-32` fixed `low` 2026-12-02 · edit_file drops new's final newline when old lacks one and the file's own follows the match, so no blank line splits a list. Unreleased: 0.20.3
- `B-M-12` fixed `low` 2026-12-02 · a running transcription says where it runs, on the tool's answer and the page, and the desktop's refusal once the job has left it. Unreleased: 0.20.3
- `T-M-31` done `playtest` 2026-12-01 at `5d1432f` · on the repository's 0.20.3 binary on a throwaway copy of `RULES.md`, gemma4 12b (`ollama/gemma4-12b-qat-64k`) through Whoopy, tool results passed as plain text as Ollama does: 8 conversations, 10 edits, each passed first time and each claim matched the tool's answer; in a copy with no-break spaces, `«»` and curly apostrophes, an `old` typed with plain ones matched loosely and said so. Found B-M-32
- `T-P-1` done `playtest` 2026-12-01 at `99225ce` · on 0.20.2~ynh1: Nextcloud's config, PHP sessions and data absent in the server's namespace, `/etc/shadow` and the env files refused to the app, `/var/log`, `/var/cache` and `/mnt` mode 000, `/var/lib` and `/var/www` hold the app's only; embedding and reranking see `bin` and `model`, speech `speech`; `/slots` 501; as the app 5432, 389, 6379 and 6787 reset, 8771, 8774, 4000 and 443 answer; in the server's cgroup `::1` and the LAN time out; the table's reject counter held only those 4 probes since the day's install
- `T-M-1` done `spec` 2026-12-01 at `5d1432f` · `tests/check_server.py` 308 of 308 against the binary; `cargo test` 44 of 44, fmt, clippy and audit clean

- `F-M-27` done `small` 2026-12-01 · edit_file's refusals open with "Not changed:"; not found, they say how far old's lines match and quote where they part. Unreleased: 0.20.3
- `F-M-28` done `small` 2026-12-01 · edit_file answers "Replaced lines a to b of X; they now read:" and the lines, the middle of more than 8 left out. Unreleased: 0.20.3
- `F-M-29` done `small` 2026-12-01 · find_files with no match says it looks at names only and points to search_documents with a sentence. Unreleased: 0.20.3
- `F-M-30` done `small` 2026-12-01 · search_documents adds a line asking for a sentence after a one- or two-word query, and with no result names find_files and list_folder. Unreleased: 0.20.3
- `F-P-15` done `medium` 2026-12-01 · the config panel in three tabs, Access, Index and Speech, with short texts and the desktop server's address in one place; Run now and Run now on the desktop on the page's Status tab, Rebuild kept in the panel. The author saw the three tabs on 0.20.2~ynh1; the token and refusal checks stay in T-P-3 and T-P-7 (0.20.0~ynh1)
- `T-P-7` done `playtest` 2026-12-01 at `99225ce` · on 0.20.2~ynh1: a test note written, then Run now on the desktop from the page's API on loopback with its headers; while it ran, Run now and Run now on the desktop both answered "A run is already going."; the run ended done, 1 indexed, 464 unchanged, embedded on the desktop, `success-ping` left, `requests/` empty; an English query sharing no word with the French note found it third. Before, 2026-11-29: the page through the portal, `check_page.py` at six sizes, the guards (401, 403) and the filters
- `T-P-3` done `playtest` 2026-12-01 at `99225ce` · on 0.20.2~ynh1: `token` prints the address, the token and how to send it, nothing else; no token or a wrong one 401; the Access tab holds "MCP token" and "Folders the token opens" (empty, both folders); `status` answers; the panel shows three tabs (the author). The author ran `token --new` and pasted it in Whoopy: the old token 401, the new 200 and `list_folder` answers; neither token in `yunohost-cli.log`'s 1739 new lines, the action's operation log or the journal. Whoopy's `/mcp/docs` not checked from here: reading its master key is blocked
- `B-M-26` fixed `medium` 2026-12-01 · edit_file ignores spaces at line ends, then at line starts, then quote styles and no-break spaces, one match at each step; a whole-file old replaces it. Unreleased: 0.20.3 not yet published
- `T-P-4` done `playtest` 2026-11-29 at `72b02d2` · on 0.19.0~ynh1: every setting, `settings.json` (the app's, 600) and `folders.json` as before, no `_only`, `_skip`, `index_*`, `token_<user>` or `whoopy_folders` left; Syncthing's choices its three folders; a file made 600 and not the app's counted 1; `*.pdf` left out on the page in a browser hid a known PDF from listing, reading and search at once, no restart, then taken out; the Nextcloud section saved unchanged from the shell, no restart. Not run: Local storage off (it is off)
- `F-P-12` wontfix 2026-11-28 · the embedding model stays chosen in the panel: a change needs root (a download, the embedding unit, both env files), which the page cannot have
- `F-P-13` done `medium` 2026-11-28 · the page's "Embed on the desktop" sends no run, Run now on the desktop only, or every full run to the remote server; the check passages wait for a run's first passage, so a run with nothing new never wakes the desktop, and a `run_index` of a few files stays on the Pi. The "Allowed remote host" for another machine was dropped: Whoopy on loopback already reaches the desktop (0.19.0~ynh1)
- `B-P-10` closed 2026-11-28 · cargo builds into `../cheruby-docs-mcp-target` (set in `cheruby-docs/.cargo/config.toml`); the upgrade copied a 132 MB folder instead of 7.9 GB, in about a second, and took 43 s in all
- `B-M-8` wontfix 2026-11-28 · voice detection took minutes per part for one evening, then recovered on its own with no cause found and has not come back
- `T-M-8` done `playtest` 2026-12-04 at `123ba64` · on 0.21.1~ynh1 with `docs-ocr`: the three pages that looped since 2026-11-29 were cleared once from the cache and read (OCR read 4 pages, 0 failed, 0 waiting); `lettre_2` p3 holds its grid of bisous and the closing line, the two certificates, the sideways photo among them, come 1st and 3rd for a certificate question, the letter's page 1st for a descriptive one, though not for its closing line alone. Before, 2026-11-28 at `84bdf65` on 0.18.1~ynh1: 116 pages read, looping pages failed alone (B-M-9), qwen3-vl kept over qwen3.5-9B.
- `B-M-9` closed 2026-11-28 · a page qwen3-vl repeats itself on no longer stops the reading of scans: Ollama's "token repeat limit" 500 fails that page alone instead of being retried as a desktop waking, and `max_tokens` 4096 ends a loop before the 300 s timeout (0.18.1~ynh1)
- `F-M-6` done `medium` 2026-11-28 · scans, the pages without text of PDFs, and images read by a vision model on the desktop through Whoopy at the time the page sets ("Read scans", 22:00 by default), after an index run, and indexed on the Pi; what is read is kept by file sha256 and page in `<user>.ocr.sqlite`, so Rebuild and a new embedding model keep it; the desktop is asked nothing when nothing waits (0.18.0~ynh1)
- `T-M-7` done `playtest` 2026-11-28 at `32f5771` · on 0.17.0~ynh2, on Whoopy's `froaky-speaches/*` route (B-P-9), faster-whisper-medium: the 17:26 Bouygues call in 71 s, then from asleep (`froaky suspend`) in 60 s, the header naming the model; the model set to the old `speaches/...` name got a 403 and left the whole 16:50 ZOOM0001 to the Pi (3 min 40 s), the header naming the model, then set back; with the desktop unplugged a 503 left it to the Pi in 8 min; the key in neither `yunohost-cli.log`'s new lines, the 5 operation logs since nor the journal. The forced-language runs left `en` transcripts of both recordings in the cache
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
- `T-M-1` done `spec` 2026-11-26 at `1dcd6ee` · `tests/check_server.py` 266 of 266 against the binary, a transcript on another model included; `cargo test` 36 of 36
- `F-M-20` done `large` 2026-11-26 · `transcribe_file` and the page's Transcribe tab on whisper.cpp's `whisper-server` on the Pi (small by default, large-v3-turbo as the choice, Silero VAD), in 10-minute parts from a cache (0.15.0~ynh1, installed 2026-11-26)
- `F-P-9` done `medium` 2026-11-26 · a pokestyle page for the docs user behind the portal, on its own loopback port: Status and Search, then Config (F-P-10) and Transcribe (F-M-20)
- `F-P-10` done `large` 2026-11-26 · the schedule, the quiet hours and the filters on the page's Config tab, in `/var/lib/cheruby-docs-mcp/settings.json`, applied live; the tool server runs the schedule, no timer; healthchecks.io gets every failure and the success of scheduled and Run now runs; the upgrade moved the panel's values, checked (0.14.0~ynh1, installed 2026-11-26)

- `B-P-6` closed 2026-11-25 · the page answered 404 on 0.13.0~ynh1: configure's folder loop kept a local `path`, which ynh_config_add_nginx took for the app's path
- `B-P-4` closed 2026-11-25 · during a run the panel said "the schedule is never." on an hourly schedule; it now says "after this run" while the timer is on
- `B-P-3` closed 2026-11-25 · a run `run_index` started pinged healthchecks.io like a timer run, so an agent could keep the check green; such a run now pings nothing
- `T-M-3` done `playtest` 2026-11-25 at `b649caf` · on disk (Syncthing Documents) and in Nextcloud (Notes): a file moved, a folder renamed, a move onto a name, into itself, into a missing folder and across folders refused; moved files kept 660, folders 770, the folder's group; a Text-locked file refused with the Text message and left unchanged; test files deleted
- `F-M-19` done 2026-11-25 · `move_file` moves or renames a file or a folder within one writable folder, on disk and in Nextcloud, never replacing, never across a share, never changing what the filters keep
- `B-P-5` closed 2026-11-25 · the four units could reach every loopback service, PostgreSQL, LDAP, the YunoHost API and Redis among them, over IPv4 and `::1`
- `F-P-8` done 2026-11-25 · the README, `doc/mcp.md`, the config panel, the New token message and `token --new` say to add the server `docs` on Whoopy's status page and to change its token in Whoopy's admin page
- `F-P-7` done 2026-11-22 · `sudo cheruby-docs-mcp token [--new]` and the gateway token named `mcp_token`, as in the other MCP apps; the read and status commands pass to the binary (0.11.0~ynh2, installed 2026-11-22)
- `F-M-18` done `small` 2026-11-22 · each tool, its arguments and its limits in `doc/mcp.md`, in the layout the other MCP apps share; the README keeps a short list and the commands name the tool each mirrors; `search_documents`' `before` documented as inclusive
- `T-P-5` done `playtest` 2026-11-21 at `ed08fb3` · no `nextcloud` group; a wrong app password refused at save, with no failed login counted; a PDF in Notes read, found and searched; an unchanged run sent one PROPFIND; a revoked password refused once each by the server, the indexer and the panel, then nothing sent, the panel naming it; a new one brought Notes back; no password in the logs. No share from another account to try
- `F-M-17` done `medium` 2026-11-21 · `run_index` asks the index unit through a request in `requests/` and a path unit, for some files or everything; each request answered in the status file; refused in the quiet hours, past 50 files or 20 waiting requests, for one waiting 5 minutes, and for everything within 15 minutes of the last full run (0.11.0)
- `F-P-6` done `large` 2026-11-21 · the tool server, the indexer and their commands one Rust binary, release `cheruby-docs-0.11.0`, with PDFium chromium/8076, the build pypdfium2 shipped; the same passages as the Python on 401 files; the upgrade kept the index (model, 4,833 passages, 428 files unchanged) and search answered by meaning in 3 s (0.11.0)
- `F-P-5` done `medium` 2026-11-19 · the redrawn icon set from ynh-app-icons 0ca6205: `conf/logo.png` and `doc/logo.svg` replaced, `logo_update/` deleted (0.10.1)
- `F-M-10` done `medium` 2026-11-19 · "Run now on the desktop" embeds a run through Whoopy's `ollama-embed/` route (Whoopy F-P-3) with a pasted key, after 20 check passages agree to 0.995 (0.9997 measured); a Whoopy error sends the rest of the run to the Pi; never used by the timer
- `F-P-2` done `medium` 2026-11-18 · embedding model chosen in the panel (EmbeddingGemma 300M, jina-embeddings-v5-text-nano, Qwen3-Embedding 0.6B, each Q8 or Q4), pinned by commit and sha256, prompts per family, a change downloads first and re-indexes; scored on 17 queries with the time of a full index: EmbeddingGemma Q8 16/17, MRR 0.88, 38 min (kept as default); EmbeddingGemma Q4 16/17, MRR 0.81, 36 min; jina Q8 16/17, MRR 0.85, 29 min; Qwen3 Q8 15/17, MRR 0.79, 112 min.
- `F-P-4` done `medium` 2026-11-18 · llama-server fetched as release `llama-server-b12223`, built by `build/llama-server.sh` in `.github/workflows/llama-server.yml` (debian:12, arm64, Cortex-A76 flags, no web UI) and pinned by sha256: nothing compiled at install, upgrade or restore, `libgomp1` the only apt dependency; on 162 passages the same vectors bit for bit as the Pi's native build, at the same speed (61 to 67 s both); the upgrade to 0.9.0 took 8 min, then the index was rebuilt once for the new binary, 326 indexed in 38 min.
- `F-M-15` done `medium` 2026-11-17 · PDFs read with pypdfium2, not pypdf: on 314 PDFs 4 s against 45 s, 1 failure against 2, the same text order, ligatures as letters, but 468 unreadable characters in 11 files against 280 in 9; words cut at a line end joined; a PDF's running headers and footers indexed once, a number matching only at a fixed distance from the page number (420 of 31,928 lines, 30 files, 9% at most); HTML and XML indexed by their text; NFKC left out, PDFium already gives letters. After a full rebuild (35 min, 315 indexed, 1 password-protected PDF failed): 16 of 17 in the top 5, mean reciprocal rank 0.84 against 0.88, 3.7 s a search; the Dell invoice 4th, not 1st, its page now read from the payment terms, under a 2013 computer order form
- `T-M-2` done `playtest` 2026-11-17 at `dddd300` · on 0.8.0 with F-M-16, after a run that indexed the user's one ods (7 passages) and one xlsx (1): the saved set 16 of 17 in the top 5, mean reciprocal rank 0.88, 3.7 s a search, 4.3 s at most, as after F-M-14; the ods 4th for a query in other words; the xlsx, a table of "HP", "HC" and numbers named ELEC/Feuil1, not in the top 5 for two, too little text to match by meaning. `read_file` gave both, sheets as headings
- `F-M-16` done `small` 2026-11-17 · pptx, odp, xlsx, ods, epub and eml read by `read_file` and the index, from their XML or with `email`, no new wheel, in a new `docs_text.py` with PDF and Word; slides and sheets as headings, in the document's order, notes left out, 20 MB unpacked at most. On the server, 11 odp, 7 ods, 1 pptx and 1 xlsx all read, 0.08 s at most; no epub or eml there to try
- `F-M-14` done `medium` 2026-11-17 · passages up to 900 characters, a file or section that fits kept whole, a longer one cut at its subheadings then paragraphs, each starting with `<file> > <heading>`; Word and ODT headings as `#`; `passages-2` joins the model in `meta`. On 17 queries (4 arXiv papers added in `Documents/Research`): MRR 0.88 against 0.90, 16 of 17 in the top 5 both, the answer in the top passage 6 of 9 both, passages 40% shorter; a section always cut on its own put the wool note 4th, so whole-when-it-fits was kept. Shipped on a tie, for the shorter passages
- `T-P-1` done `playtest` 2026-11-16 at `f2cab55` · on 0.7.0: 401 without a token; the tool server sees Documents only under Syncthing, not Nextcloud, PHP sessions, the env files or `/etc/shadow`, its code and index read-only; the embedding and reranking units see `bin/` and `model/` only, `/slots` 501 on both
- `T-M-2` done `playtest` 2026-11-16 at `f2cab55` · on 0.7.0 with `tests/eval_search.py`: 9 of 9 in the top 5, mean reciprocal rank 0.87, 3.8 s a search, 4.1 s at most, against 7 of 9, 0.71 and 0.1 s before
- `F-M-12` done `medium` 2026-11-16 · the fused top 30, by file name and first 300 characters, reordered by jina-reranker-v2-base-multilingual (CC-BY-NC-4.0) in its own unit, the best passage per file; bge-reranker-v2-m3 (8 of 9, 12 s) and Qwen3-Reranker-0.6B (8 of 9, 37 s) measured and set aside; the fused order kept, and said, when it fails
- `F-M-13` done `small` 2026-11-16 · `tests/eval_search.py` scores `search_documents` on a running server against a private query set, rank and time per query, top 5 count and mean reciprocal rank
- `F-P-3` done `small` 2026-11-16 · "Whoopy access" picked from the open folders, a saved label no longer open kept among the choices to be removed
- `T-P-1` done `playtest` 2026-11-16 at `bf59279` · on 0.6.1: 401 without a token; Nextcloud, Syncthing, the other Syncthing folders, `docs.env` and `/etc/shadow` out of the tool server's reach; its code and index read-only even to root; the embedding unit sees `bin/` and `model/` only, `/slots` 501; an index run without the old `RuntimeMaxSec` warning
- `B-M-2` closed 2026-11-16 · a revoked app password was tried again by the panel, the indexer and the server until Nextcloud held back every login from loopback; now one refusal stops the tries until a new password, and a 429 is named
- `B-P-1` closed 2026-11-16 · `RuntimeMaxSec` is ignored for a oneshot unit, so a stuck run blocked the timer; `TimeoutStartSec=6h` fails it, checked on a throwaway unit
- `B-P-2` closed 2026-11-16 · the panel said "could not be checked" for every folder on disk: `find` fails when it starts in YunoHost's root-only working folder; it now starts from `/`
- `T-M-2` done `playtest` 2026-11-16 at `3df4e18` · after a restore and a full rebuild, the same 5 of 7 documents in the top 5 as on 2026-11-11, the same two missed (F-M-12), 0.2 s a search
- `T-P-5` done `playtest` 2026-11-16 at `3df4e18` · an app password revoked in Nextcloud cut Notes off, and a new one pasted in the panel brought it back; neither app password in the new lines of `yunohost-cli.log` nor the 33 operation files since the restore
- `T-P-1` done `playtest` 2026-11-16 at `1fa9784` · 401 without a token; the tool server sees only its code, its index and Documents, not Nextcloud, Syncthing, the other Syncthing folders, the env files, `settings.yml`, `/etc/shadow`, PHP sessions or `/mnt`; the embedding unit sees `bin/` and `model/` only, `/slots` 501; the indexer writes in its index folder only
- `B-M-1` closed 2026-11-16 · four music scores past the model's 2048 tokens failed for good; a refused text is now embedded by its start, and a file failed by the embedding server retried, which indexed all four
- `F-M-11` done `large` 2026-11-16 · `write_file` and `create_folder` in the folders marked writable per source, never a delete, never through a link or a hard link, never the last 2 GB; disk folders mounted read-write only when writable; receive-only Syncthing folders and the multimedia and backup shares stay read-only; the panel says what cannot be changed, Nextcloud's through its permissions
- `F-P-1` done `medium` 2026-11-16 · index schedule as presets or cron, trimmed of quiet hours (01-06 by default) at which a run also stops; Index runs in the panel with its status, Run now and Rebuild
- `F-M-9` done `large` 2026-11-11 · a Nextcloud source read over WebDAV on loopback, PROPFIND and GET only, shares included; an app password made in Nextcloud and pasted in the panel, with an optional other login for read-only shares; the indexer lists only folders whose ETag changed and keeps what Nextcloud does not list; `Notes` moved over from Local storage
- `F-M-8` done `large` 2026-11-10 · one user, Syncthing and local sources with only/skip patterns, chosen in the config panel with a readability status per folder; links judged by where they lead; the old `folders` setting migrated on upgrade
- `F-M-7` done `medium` 2026-11-10 · one Whoopy token, for a user and some of their folders, shown in the config panel with its address and a "New token" button; it searches that user's index, its folders only; no token is traced any more, so none reaches `yunohost-cli.log`
- `F-M-5` done `large` 2026-11-09 · `search_documents` by meaning and keywords on an hourly index (llama-server built on the Pi, EmbeddingGemma 300M, numpy, FTS5): 288 files indexed in 31 min, 10 of 10 test documents in the top 5; healthchecks.io pinged; the model offered through Whoopy as `embeddinggemma` (Whoopy F-P-2)
- `F-M-4` done `large` 2026-11-09 · list, find and read the author's folders through Whoopy; Claude Code and Hermes Agent each found and read a document with a key of their own
