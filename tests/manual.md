# Manual checks

The tier-4 checks of `tests/checks.toml`: what a script cannot decide, done
by hand on a server with the app installed. Each section is named after its
check. After a pass, record it from the repository root:

```bash
python3 tests/tools/checks.py pass <check> "<result line>"
```

`python3 tests/tools/checks.py status` says which ones a change has made
due. Most start with an upgrade to the version under test, which restarts
the tool server: pick a quiet time.

## Working from a shell

- **A panel field** is saved with `yunohost app config set cheruby-docs-mcp
  <tab>.<section>.<field> -v <value>`. **A button** is pressed with
  `yunohost app action run cheruby-docs-mcp <tab>.<section>.<button>`
  (`main.mcp.new_token`, `index.rebuild.rebuild_index`): `config set` on a
  button runs nothing and says "Nothing has changed".
- **A field whose `visible` names another** fails alone with a `KeyError`:
  the shell sends only that field, the web admin sends them all. Set the
  section instead: `config set cheruby-docs-mcp main.<section> -a
  "a=...&b=..."`.
- **The page's settings** are changed on the page, or on its loopback port
  (`port_page`) with the page's own headers: `X-Panel-Token` (setting
  `panel_token`, from a file), the portal's `Authorization: Basic
  base64(<docs user>:-)` and, for a POST, `Sec-Fetch-Site: same-origin`.
  `POST /api/settings` takes the whole settings, as `GET` gives them.
- **Secrets never go on a command line**, where `sudo` logs them. Compare a
  fingerprint (`... | sha256sum | cut -c1-12`), and look for a secret in a
  log with `grep -cf <file holding it>`.
- **The panel's status check sends its own PROPFIND** (`curl` in the
  Nextcloud access log) whenever a button or `config get` loads the panel:
  count only the indexer's requests (no user agent).
- **The tools with the token**: any MCP client, or a JSON-RPC `tools/call`
  posted to `/mcp` with `Authorization: Bearer <token>` from a file.

## writes (T-M-3) · writes land in the writable folders only

1. Mark a test folder writable in the panel. A label of another source, or a
   folder under `/home/yunohost.multimedia`, is refused at save.
2. The status under the source says what the app cannot change; run the
   `chmod -R g+w` it gives, on the test folder only.
3. With the token: `list_folder` shows `(writable)`; `write_file` creates
   `<label>/Cheruby/test.md`, then replaces it; `read_file` reads it back. A
   read-only folder, a `.pdf`, a hidden name, `..` and a path through a link
   are refused.
4. Inside the unit's namespace, a write to a read-only folder fails
   (`touch` as the app: read-only file system).
5. `move_file` a test file to a subfolder, then rename a test folder, on
   disk and in Nextcloud. A move onto an existing name, into another folder
   or into itself is refused. A file open in Nextcloud's Text refuses
   `write_file` with a message naming the Text editor.
6. Delete the test files by hand.

**Pass:** a new file is 660, in the folder's group, and syncs to a device;
a replaced or moved file keeps its owner and mode; a device with file
versioning holds the old content; every refusal as listed.

## remote-index (T-M-4) · a first index embedded on the remote server agrees with the local one

1. On the remote AI server, make a key allowed only the embedding model.
   Paste it and the model under "Remote embedding", on the panel's Index
   tab. Note the line count of `yunohost-cli.log`.
2. Rebuild the index, then press "Run now on the remote server" on the
   page's Status tab, the remote server asleep if it sleeps.
   `journalctl -u cheruby-docs-mcp-index` says it embeds on the remote
   server; Status says "Embedded on: the remote server".
3. Take the remote server off the network during a second run: the run ends
   done, locally, with no file failed for it.
4. `grep -cf <file holding the key>` on the new lines of
   `yunohost-cli.log` and on the config operation logs.

**Pass:** the run is faster than a full local run; `search-quality` on
that index is as good as on the local one; the key appears in no log (0).

## run-index (T-M-5) · an agent's run_index reaches the index and nothing else

1. `systemctl is-active cheruby-docs-mcp-index.path` says active.
2. With the token, `write_file` a test note with a word found nowhere
   else, then `run_index` with its path: the answer says it is indexed
   within a minute, `search_documents` finds it, and `journalctl -u
   cheruby-docs-mcp-index` shows a run of that one file.
3. `run_index` with no files answers at once, and the run checks every
   file. `..`, a hidden name and a folder of another source are refused.
4. Inside the server's namespace (`nsenter -t <pid> -m`, as the app), a
   write to `<data dir>/<user>.sqlite` or the status file fails (read-only
   file system); one to `<data dir>/requests/` works.
5. Delete the test note by hand.

**Pass:** `<data dir>/requests` is empty after each run, and the path unit
did not start the index unit again (`systemctl show
cheruby-docs-mcp-index -p NRestarts`, and the journal).

## speech-local (T-M-6) · local transcription

1. With the token, `transcribe_file` a recording of a few minutes, then one
   of a quarter of an hour or more, the engine `local`.
2. Restart the service during the long one, then call again: it resumes
   from the parts already done.
3. Ask for a file that is not a recording, and one outside the folders.

**Pass:** both transcripts read right, with times; the first line names the
length, the language and "local"; the restart loses only the part in
progress; the bad file is refused without showing a real path.

## speech-remote (T-M-7) · remote transcription and its fallback

1. On the Speech tab, give the remote server's speech model and its key,
   "Use the remote server" set to "when an agent or the page asks for it".
2. `transcribe_file` a recording of a quarter of an hour with the engine
   `remote`, the remote server awake, then again on another recording with
   it asleep.
3. Give a model the key does not allow: the recording is done locally. Take
   the remote server off the network during a transcription: the rest is
   done locally after three minutes at most.

**Pass:** the remote runs are faster than local ones and say "remote" on
their first line; each failure leaves the work to this server, with no part
lost; the key appears in no log.

## ocr (T-M-8) · scans are read on the remote server and found by meaning

1. On the remote AI server, make a key allowed only a vision model; paste
   it and the model under "Reading scans". Note the line count of
   `yunohost-cli.log`.
2. On the page, Config, set "Read scans" a few minutes ahead, the remote
   server asleep if it sleeps. `journalctl -u cheruby-docs-mcp` says "index
   run and OCR pass asked for <user>"; `journalctl -u
   cheruby-docs-mcp-index` ends with "OCR read N pages"; the Status tab
   shows "Scans last read".
3. `search_documents` finds a scanned document by words only its picture
   holds; the panel's files by status hold fewer waiting for OCR.
4. Set the time again: the next pass reads nothing, and the remote server
   gets no request. Rebuild, then Run now: the scans are indexed again
   without a request to the remote server.

**Pass:** as described, and `grep -cf <file holding the key>` on the new
log lines gives 0.

## agent-edits (T-M-31) · a small model edits a note with the tools

What it proves: the writing tools' answers are clear enough for a small
local model to edit a file right.

1. Build the binary, then start `cheruby-docs serve` on a throwaway folder
   (`DOCS_FOLDERS_FILE` with one writable local label, `DOCS_TOKEN` from a
   file, the installed embedding and reranking ports) on a spare port. Put
   in it a copy of a real note, and a second copy with no-break spaces,
   `«»` and curly apostrophes to test the loose match.
2. A short loop gives a small model with tool calls the server's
   `tools/list` as OpenAI tools, calls each tool it asks for, and hands back
   the result's text only (some servers drop the error flag).
3. Ask for a one-line addition, then a two-part edit in another language,
   five to eight times each, restoring the copy each time; `diff` it after
   each.

**Pass:** each edit lands, or the model fixes it after one refusal, and its
last message claims nothing the tools' answers did not show. Revoke the key
it used.

## package-check · the lifecycle in CI

What it proves: install, backup and restore, upgrade, upgrade from the last
release and change_url, in YunoHost's own `package_check`, on a throwaway
arm64 container.

1. Run the `package_check` workflow (`gh workflow run package_check`), or
   push a change to a file it covers.
2. Read the result, the linter's errors included.

**Pass:** every test but the linter's passes. Record it with
`python3 tests/tools/checks.py ci package-check`, which reads the run and
refuses when a covered file changed since the commit it tested.

## backup-restore (T-P-2) · backup and restore keep the tokens, the scans read and the transcripts

1. Run `apt-get -s autoremove` first: a remove triggers it. `apt-mark
   manual` what it would take, for the test, and `apt-mark auto` after.
2. Note a fingerprint of the token.
3. `yunohost backup create --apps cheruby-docs-mcp`, remove with `--purge`,
   restore.

**Pass:** the same fingerprint, and the token answers; the ping settings
are back; the index is rebuilt on the schedule;
`/var/lib/cheruby-docs-mcp/settings.json` is back as it was, the app's,
mode 600. The OCR cache (`select count(*) from pages`) and `transcripts/`
(a marker file when it is empty) came from the archive: both the same and
the app's, and the first run finds no scan waiting again. The token is in
no operation log.

The restore runs `apt update --error-on=any`, so any stale package
repository fails it. A failed restore leaves the app registered, its
settings and data folder, but no code and no units: wait until `apt-get
update` prints no `E:`, then `app remove` it and restore again.

## upgrade-settings (T-P-4) · an upgrade keeps every setting

1. Note `mcp_folders`, each source's `_folders`, `_only` and `_skip`, and
   the index settings (`yunohost app setting`), then upgrade.
2. `/var/lib/cheruby-docs-mcp/settings.json` holds the same schedule, quiet
   hours and patterns, owned by the app, mode 600; `folders.json` holds the
   same labels and paths, each with its source; with the token,
   `list_folder` shows the same folders as before.
3. In the panel: Syncthing's choices are its folders; each source's status
   lists its folders. A file of mode 600 in a folder makes its status count 1.
4. On the page, Config, add `*.pdf` to a source's "Leave out" and save. A
   known PDF is no longer listed, `read_file` says not found, and
   `search_documents` returns none of its passages before the next index
   run; the service did not restart. Take it out again.
5. Turn Local storage off and save: its folders leave `list_folder`. Save
   again with nothing changed: no restart (no `MCP at` line in `journalctl
   -u cheruby-docs-mcp`). The message is "Config updated", not "Nothing has
   changed": `nextcloud_password` always looks changed.

**Pass:** every step as described.

## nextcloud (T-P-5) · Nextcloud folders are read through Nextcloud only

1. Upgrade. Note the line count of `yunohost-cli.log`.
2. `systemctl show cheruby-docs-mcp -p SupplementaryGroups` has no
   `nextcloud`.
3. In Nextcloud, make an app password (Personal settings, Security, Devices
   & sessions); paste it in the panel and save. A wrong one is refused at
   save. The status says "can be read".
4. With the token: `list_folder`, `read_file` on a PDF and `find_files` in
   it answer; a file another user shares into it is listed.
5. After the next index run, `search_documents` finds a passage of it; the
   run after that indexes nothing new and sends one PROPFIND for the folder
   (the Nextcloud access log).
6. Revoke the password in Nextcloud: the status says Nextcloud refuses it.

**Pass:** every step as described, and `grep -cf <file holding the
password>` on the new lines of `yunohost-cli.log` and the config operation
logs gives 0.

## schedule (T-P-6) · the index runs on the schedule chosen on the page

1. `systemctl list-timers` shows no `cheruby-docs-mcp-index.timer`.
2. On the page, Config, set "Refresh the index" to every 6 hours: the next
   run falls at 00:20, 06:20, 12:20 or 18:20, skipping the quiet hours, as
   `sudo cheruby-docs-mcp status` says too. A custom `*/30 8-20 * * *` is
   kept; one that falls only in the quiet hours is refused at save. "Never"
   says "none: the schedule is never." A custom schedule a few minutes
   ahead: at that minute `journalctl -u cheruby-docs-mcp` says "index run
   asked for <user>, on schedule" and the index unit runs.
3. Status tab, "Run now": it shows "Running now", then the last run, what it
   did, and the files by status. Pressed again during the run, it says "A
   run is already going".
4. With quiet hours over the current hour, "Run now" still runs; the index
   service started by hand (`systemctl start cheruby-docs-mcp-index`) logs
   "no run now".
5. "Rebuild" during a run: the run stops, `<user>.work.sqlite` is gone,
   `search_documents` still answers, and the next run indexes every file.
6. Stop the tool server across a due minute, then start it: it asks for
   the missed run at once ("missed while the server was stopped").
7. With a ping address set: a failing run pings `/fail`; a scheduled run
   that succeeds pings success; a `run_index` run sends nothing. To fail a
   run, copy `settings.json` aside, empty it, then Run now, and put it back
   at once: the server refuses to start on it. Stopping the embedding
   server does not work, since the index unit starts it again. This step
   sends a real alert to whoever watches the check; the next scheduled
   success clears it.

**Pass:** the runs follow each schedule, the status matches `journalctl -u
cheruby-docs-mcp-index`, and the settings are put back at the end.

## page (T-P-7) · the page through the portal

1. In a browser, sign in to the portal as the app's user and open the
   page.
2. Every tab (Status, Search, Transcribe, Config) loads with no script
   error, at a desktop width and a phone width; Search finds a document;
   Status shows the last run and where it ran.

**Pass:** nothing overflows, overlaps or hides at either width, and every
label reads "local" and "remote" for where the work runs.

## change-url (T-P-8) · moving the app to another path

1. `yunohost app change-url cheruby-docs-mcp -d <domain> -p /docs-test`.
2. Through the portal, the page at the new path: Search and Config work.
   The old path no longer answers.
3. Move it back, and check the same.

**Pass:** as described, and the token in no operation log. CI runs the
mechanics (`package-check`).

## docs · the docs say what the package does

1. `python3 tests/tools/checks.py why docs` lists what changed since the
   last pass.
2. Read each change, then every page of `README.md` and `doc/` that speaks
   of it: the install questions, the panel, the routes, the page, the
   commands and the tools.

**Pass:** no page says something the package no longer does, and nothing a
user meets goes unexplained.
