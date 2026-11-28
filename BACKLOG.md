# BACKLOG

A YunoHost app on the homelab that lets one user's AI agents, through any
MCP client on the server, list, find, read and then search by meaning that user's own
folders, and write only where the user allows, without waking the desktop.

## Categories

| Letter | Covers |
|---|---|
| `M` | The MCP tools and what they can reach |
| `P` | The packaging, the lifecycle scripts and the sandbox |

## Bugs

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

### B-M-8 · voice detection once took minutes per part

`open` `medium` `filed 2026-11-27`

whisper-server's Silero voice detection takes about 5 s per ten-minute
part, but took 150 to 275 s per part for one evening, with the same binary,
models and unit. A 10-minute recording then took about 14 minutes on
whisper small, three times what T-M-6 measured, and an agent's calls gave
up long before.

2026-11-27, on 0.17.0~ynh1: back to normal without a cause found. A
synthetic ten-minute part took 8 s of voice detection on the same process,
an hour after the slow runs and before any restart; after the upgrade, the
same 10-minute recording took 2.7 s of detection and 2.6 minutes in all.
No throttling since boot, nothing else busy on the CPU; swap was in use.
The slowness lasted about 20 minutes, from the first request to the speech
server after seven hours idle.

**Check:** when a transcription on the Pi is slow, compare successive
`vad time` lines in the speech unit's journal (a running total per process)
with `free -m`, swap activity and `top` at that moment. Close after a few
weeks without a part taking more than its own length.

### B-P-10 · an upgrade from the repository copies 7.6 GB of build output

`open` `small` `filed 2026-11-28`

Cargo builds into `cheruby-docs/target/`, inside the repository, 7.6 GB on
2026-11-28. Upgrades here are run with `-u` on the local folder, and
YunoHost copies that whole folder, whatever git ignores. The "ships
except" line in `CLAUDE.md` holds for the published repository only.
cheruby-search-mcp had the same problem at 3.3 GB (its B-P-3). The copy
happens before the operation log starts, so its size here is unmeasured.

**Fix:** as in cheruby-search-mcp: `cheruby-docs/.cargo/config.toml` with
`target-dir = "../../cheruby-docs-mcp-target"`, then the paths in
`tests/check_server.py` (`BIN`, `PDFIUM`, its docstring), `CLAUDE.md` and
`.gitignore`. Move the existing `target/` there rather than rebuild it.
Close once an upgrade copies under 1 GB.

## Features

### F-P-12 · the embedding model chosen on the page

`todo` `medium` `filed 2026-11-25`

After F-P-10. The panel still chooses the embedding model, and the change
needs root: a download, the embedding unit's model and memory, the model id
in both env files.

**Do:** the page asks, a root oneshot started by a path unit fetches the
model from a pinned table (the manifest's sources), checks its sha256,
stops the index, renders the embedding unit and restarts it. The request
names a model only; root never follows a link of the app's.

### F-P-13 · embed on a remote OpenAI-compatible endpoint, always or on demand

`todo` `medium` `filed 2026-11-25`

After F-P-10. "Run now on the desktop" is the only remote embedding, Whoopy
on loopback the only endpoint.

**Do:** on the page, the engine: local, or a remote endpoint always or on
demand, its key never shown back. Its URL resolves to loopback unless the
panel's "Allowed remote host" opens another, which configure adds to the
units' `IPAddressAllow` and the nftables table. The cosine check stays.

### F-M-22 · speaker labels in transcripts

`todo` `medium` `filed 2026-11-25`

Blocked: Speaches 0.9's `/v1/audio/diarization` (pyannote community-1,
gated, a Hugging Face token) is not in froaky's image, and pyannote may not
run on the 1080 Ti.

**Do:** once it runs on the desktop, merge its speaker turns with the
transcript's segments.

## Tests

### T-M-8 · scans are read on the desktop and found by meaning

`todo` `playtest` `filed 2026-11-28`

**Last:** 2026-11-28 at `7c5c4fe`, on 0.18.1~ynh1 with
`ollama/qwen3-vl-8b-48k:latest`: the page's time left the request each
time; 116 pages read in all, clean French with its layout, files waiting
for OCR 89 to 2; a looping page now fails in 1 to 2.5 min and the pass
goes on (B-M-9, found on 0.18.0); four questions aimed at scans found one
first or second, their text from the vision model only; a second pass
read and failed nothing; the key in neither `yunohost-cli.log`, today's 12
operation logs nor the journal. qwen3.5-9B on 5 scans (12 pages): 0.93 to
1.00 alike where both read, accents and tables a little better, but 4 pages
cut at 4096 tokens and 110 s a page against about 25: qwen3-vl kept. Not
done: Rebuild then Run now from the cache.

**Check (first run):** upgrade to 0.18.0~ynh1, with a Whoopy key allowed only the
vision model, pasted under "Reading scans". Set "Read scans" a few minutes
ahead with the desktop asleep: it wakes, the pass reads the scans waiting,
and `search_documents` finds one by words only its picture holds. The next
pass sends nothing; Rebuild then Run now indexes them again from what was
kept, with no request to the desktop. Compare qwen3-vl and qwen3.5-9B on the
same five scans by the text read, and keep the better as the README's
example. The key is in no new line of `yunohost-cli.log` nor in the config
operation logs. The kb's recipe has the steps.

### T-M-6 · a recording is transcribed on the Pi

`todo` `playtest` `filed 2026-11-26`

**Last:** 2026-11-26 at `8810fbb`, on 0.15.0~ynh1: a 17-minute `.m4a` in Nextcloud in 4.5 min and one in Syncthing in 4.6 (whisper small, about 16 s a minute of audio), French found; progress on each call; a restart carried on after the part done; only `transcripts` writable in the server's namespace; the page's Transcribe from a Nextcloud folder and from an upload through the portal, copied and downloaded; an agent saved the cleaned text with `write_file` and moved the `.m4a` with `move_file`; a non-audio `.mp3` failed with ffmpeg's message, no real path; the panel to large-v3-turbo (a 16:50 `.oga` upload transcribed, French found) and back to small. Found B-M-4 and B-M-5.

Reopened by B-M-4 and B-M-5: the text joins a word cut between segments,
and the cache key holds the model.

**Check:** upgrade to 0.15.1~ynh1. Transcribe again a recording done on
0.15.0 (the Bouygues call): "factures" and "poche" read as one word, with
and without times. Switch the panel to large-v3-turbo: the same recording
is transcribed again and the header names turbo; back to small, it comes
from the cache at once.

### T-P-8 · the page moves with change-url

`todo` `playtest` `filed 2026-11-27`

**Check:** upgrade to 0.17.0~ynh2, then `sudo yunohost app change-url
cheruby-docs-mcp -d <domain> -p /docs-test`. Through the portal the new
path asks for the login and the old one is gone; as the docs user the page
opens, Search finds the electricity bills and a Config save holds; the
panel token is in no log of the operation. Move back to `/docs`.

### T-P-7 · the page opens for the docs user only

`todo` `playtest` `filed 2026-11-25`

**Last:** 2026-11-25 at `27c56cb`, 0.13.0~ynh1 installed at
`gigaturbo.fr/docs`: on the loopback port with nginx's headers, Status as
the docs user matched `status`, Search found the electricity bills, another
portal user 403, no panel token 401, a POST without same-origin 403;
Whoopy's `/mcp` still listed its eight tools; the panel token in no log.
Not done: a login through the portal in a browser, and `check_page.py` on
the live page (passed on a local server). 2026-11-26 on 0.14.0~ynh1:
`check_page.py` on the live page, no fault at the six sizes, Config
included; `/api/settings` without the panel token 401, a POST without
same-origin 403. Still not done: the portal login in a browser. The upgrade left the tile hidden
(YunoHost sets `show_tile` before the url on that first upgrade): turned on
by hand.

**Check:** through the portal, the docs user opens the page, Status matches
`sudo cheruby-docs-mcp status`, Search finds a known document; another user
is refused by the portal; `curl` on the loopback port without the panel
token gets 401; on Config, a filter saved hides its files from the agents
at once and a bad cron is refused; `check_page.py` at every size, with no
fault; the panel token in no log.

### T-M-5 · an agent's run_index reaches the index and nothing else

`todo` `playtest` `filed 2026-11-21`

**Last:** 2026-11-21 at `940adcd`, on 0.11.0: `run_index` of one PDF answered "indexed" in 1 s and ran that file only; `..` refused; inside the server's namespace only `requests/` writable; the path unit never restarted the indexer.

Reopened by B-P-3: the index unit's first step decides a tools' run, and a request waiting at a timer run is now answered by the full run.

2026-11-25 at `5b8fad7`, 0.12.1~ynh1 installed: `run-index` of one note skipped `ping@start` and `ping@0` on their condition and left `tools-run`; Run now then sent both pings and dropped it. The rest of the check not run.

**Check:** the skill's T-M-5, plus: after a `run_index`, `journalctl -u 'cheruby-docs-mcp-ping@*'` shows the ping units skipped on their condition, and healthchecks.io logged nothing; "Run now" still pings start and success.

### T-P-6 · the index runs on the schedule chosen on the page

`todo` `playtest` `filed 2026-11-21`

**Last:** 2026-11-26 at `8f57f11`, 0.14.0~ynh1, in part: no timer left; at 14:20 the server asked for the run, the path unit started it (440 unchanged, 1 s) and the success ping went out; the page's next run then 15:20. Not done: the other schedules, quiet hours, Run now, Rebuild, the catch-up after a stop, a failed run's `/fail`.

**Check:** the skill's T-P-6.

### T-P-4 · the upgrade keeps the folders and filters, and the sources choose them

`todo` `playtest` `filed 2026-11-10`

**Last:** 2026-11-26 at `8f57f11`, 0.14.0~ynh1, in part: the upgrade wrote `settings.json` (hourly, the custom line kept, 01-06, no filters), the app's, mode 600, and deleted the panel's `index_*`, `_only` and `_skip`; `folders.json` gives Documents as Syncthing and Notes as Nextcloud; `*.pdf` left out on the page hid every PDF from `find` with no restart, then taken out. Not done: the panel's statuses and sources, `read_file` and search on a filtered file. Before: 2026-11-21 at `ed08fb3`, all steps on the panel.

**Check:** the skill's T-P-4.

### T-P-1 · the installed server reads only its folders

`todo` `playtest` `filed 2026-11-16`

**Last:** 2026-11-25 at `b649caf`, on 0.12.0~ynh1: the loopback table loaded, the units' ports only.

Reopened by B-P-3, then F-P-10: `/var/lib` is a read-only tmpfs in the
tool server and the indexer, with the app's settings folder bound back.

**Check:** the skill's T-P-1.

### T-P-3 · the MCP token, from the panel and the command, stays out of the logs

`todo` `playtest` `filed 2026-11-22`

**Last:** 2026-11-25 at `b649caf`, 0.12.0~ynh1 installed: `mcp_token`
kept its fingerprint, neither token in the upgrade's lines of
`yunohost-cli.log` or its operation logs. The new wording (F-P-8) not seen
in the panel, and `token --new` still not run: it breaks Whoopy's `docs`
server until the new token is pasted in Whoopy's admin page.
Before: 2026-11-22 at `940062b`, `whoopy_token` gone, the command showed
both tokens and refused `serve`, Whoopy's `/mcp/docs` listed seven tools.

Reopened by F-P-7: the token's setting, panel section and rotation path
changed. Last done 2026-11-21 at `ed08fb3`: Whoopy access narrowed to two folders then one, New
token: the new token saw Documents only, the old one 401; neither token in
`yunohost-cli.log` or the operation logs from this app.

**Last:** 2026-11-26 at `a414cc6`, 0.16.0~ynh1 upgraded, in part: `mcp_token`
kept its fingerprint, `whoopy_folders` and `token_<user>` gone, `token`
prints the one token, no token 401; "MCP access" narrowed to Notes:
`list_folder` Notes only, Documents refused, search from Notes only; back to
all; the token in neither `yunohost-cli.log`'s new lines nor the operation
logs. Not done: "New token", which breaks Whoopy's `docs` until pasted there.


**Check:** after the upgrade, `sudo cheruby-docs-mcp token` shows the same
token as before, alone, and Whoopy's `/mcp/docs` still answers; the old
`token_<user>` gets 401;
`sudo cheruby-docs-mcp token --new` prints no token, the old one gets 401,
the new one 200 once pasted in Whoopy; no token in `yunohost-cli.log`; the
panel shows "MCP access" with the folders it had and "MCP token"; `sudo cheruby-docs-mcp status` answers as the
binary did.

## Closed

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
- `T-P-2` done `playtest` 2026-11-26 at `a414cc6` · on 0.16.0~ynh1, nothing to autoremove: backup, remove (command gone), restore; `mcp_token` fingerprint and `settings.json` the same, the app's, 600; no `whoopy_*` or `token_<user>`; the token lists nine tools; the token in neither the CLI log's new lines nor the operation logs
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
- `T-M-2` done `playtest` 2026-11-21 at `ed08fb3` · on 0.11.0: 16 of 17 in the top 5, mean reciprocal rank 0.88, 4.1 s at most, 3.5 s a search, as on 2026-11-18; the publications list still missed; the same on an index embedded on the desktop
- `T-P-5` done `playtest` 2026-11-21 at `ed08fb3` · no `nextcloud` group; a wrong app password refused at save, with no failed login counted; a PDF in Notes read, found and searched; an unchanged run sent one PROPFIND; a revoked password refused once each by the server, the indexer and the panel, then nothing sent, the panel naming it; a new one brought Notes back; no password in the logs. No share from another account to try
- `T-M-4` done `playtest` 2026-11-21 at `ed08fb3` · 340 files indexed on the desktop in 2 min, the same search as the Pi's index; Whoopy stopped 30 s into a run: the run went on on the Pi and ended done in 36 min, no file failed for it; the key in no log. The Whoopy key first allowed only `ollama/...` and got 403, the run then on the Pi as it should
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
