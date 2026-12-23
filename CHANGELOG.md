# Changelog

## 0.25.0~ynh1 (2026-12-23)

- [x] **FEAT** keyword search matches other forms of a word in French and English, so "loyers" finds "loyer"; the first index run after the upgrade prepares it without reading the files again

## 0.24.0~ynh1 (2026-12-23)

- [x] **FEAT** search keeps the order by meaning and keywords beside the reranker's, so a file both rank first is not dropped

## 0.23.0~ynh1 (2026-12-23)

- [x] **FEAT** search orders its results knowing each file's folders, so a note and a screenshot of the same name are told apart

## 0.22.2~ynh1 (2026-12-18)

- [x] **FIX** a remote transcription that stops answering moves to the local server after three minutes instead of waiting

## 0.22.1~ynh1 (2026-12-18)

- [x] **FIX** remote transcription works again with Speaches in batched mode, instead of waiting three minutes and running on the local server
- [x] **PKG** the panel's model choices pass YunoHost's linter; the upgrade rewrites the saved model names

## 0.22.0~ynh4 (2026-12-13)

- [x] **DOC** first steps shown after install, a short admin manual in the webadmin, and the docs rewritten as a manual

## 0.22.0~ynh3 (2026-12-13)

- [x] **FIX** the copy of the scans read that a backup leaves in the data folder is root's alone

## 0.22.0~ynh2 (2026-12-13)

- [x] **FIX** a restore, or a reinstall, keeps the scans already read and the transcripts, and a backup now carries them

## 0.22.0~ynh1 (2026-12-09)

- [x] **FEAT** the tools, page, panel and docs say "local" and "remote" instead of naming the machines
- [x] **FEAT** `transcribe_file`'s `engine` takes `local` or `remote`; `pi` and `desktop` are refused, and a transcript cached before is made again when asked again
- [x] **FEAT** the page's "Embed on the remote server" and the panel's "Use the remote server" store `local` for never; the upgrade rewrites a stored `pi`
- [x] **FEAT** the command `check-desktop` is now `check-remote`

## 0.21.3~ynh1 (2026-12-08)

- [x] **FIX** a write the folder's permissions refuse names the folder or file that blocks it and asks for the admin, instead of "Permission denied"
- [x] **FIX** serde_json 1.0.157: a deeply nested request can no longer overflow the stack (RUSTSEC-2026-0650)

## 0.21.2~ynh1 (2026-12-05)

- [x] **FEAT** the page's Status tab shows the reading of scans under its own subtitle, apart from the index runs, with the next reading

## 0.21.1~ynh1 (2026-12-04)

- [x] **FIX** a page the vision model repeats itself on is read again with a penalty on repeating, and turned a quarter each way; the longest answer is kept
- [x] **FIX** the pages that failed that way before are read again once
- [x] **FEAT** "Turn looping pages" on the page's Config tab: turning can be switched off

## 0.21.0~ynh1 (2026-12-03)

- [x] **FEAT** Read scans now, on the page's Status tab, runs the index then reads the waiting scans at once, even in the quiet hours
- [x] **FIX** a Run now asked at the same time as the night's reading of scans no longer skips the reading

## 0.20.4~ynh1 (2026-12-02)

- [x] **FIX** the time left on a transcription falls while a part decodes, instead of growing
- [x] **FIX** an index run that fails at its start shows as failed, with why, on the page and in the panel
- [x] **FIX** run_index keeps 15 minutes between two runs of every folder, even with a run of a few files between them

## 0.20.3~ynh1 (2026-12-02)

- [x] **FIX** a transcription under way says whether it runs on the Pi or the desktop, and why the desktop gave it up
- [x] **FIX** edit_file no longer leaves a blank line when new ends with a newline old lacks
- [x] **FIX** edit_file accepts an old that differs from the file only by spaces, quote styles or no-break spaces, and says so; an old holding the whole file replaces it
- [x] **FEAT** edit_file's refusals open with "Not changed:" and quote the line where old stops matching the file
- [x] **FEAT** edit_file answers with the changed lines as they now read
- [x] **FEAT** find_files with no match points to search_documents for documents about the subject
- [x] **FEAT** search_documents asks for a sentence when given one or two words, and with no result points to find_files and list_folder

## 0.20.2~ynh1 (2026-11-29)

- [x] **FIX** the page's Tools menu looks and behaves as Froaky's: an arrow that turns, the open tab shaded, the current view marked by a bar, a row of tabs on a phone

## 0.20.1~ynh1 (2026-11-29)

- [x] **FEAT** the page's Search and Transcribe are in a Tools menu; on a wide screen Folders sits beside Servers and Transcript beside its forms, and labels go above their inputs in a narrow panel

## 0.20.0~ynh1 (2026-11-29)

- [x] **FEAT** Run now and Run now on the desktop are on the page's Status tab; Rebuild stays in the config panel
- [x] **DOC** the config panel is in three tabs, Access, Index and Speech, with short texts, and the desktop server's address in one place

## 0.19.0~ynh1 (2026-11-28)

- [x] **FEAT** the app's page chooses where index runs embed: never on the desktop, with Run now on the desktop only, or every run; a run with nothing new never wakes the desktop
- [x] **DOC** the help, the docs and the token messages name no gateway: give a new token to the apps that use it, and a model as the remote server names it, best a job alias

## 0.18.1~ynh1 (2026-11-28)

- A page the vision model repeats itself on fails alone, at once, and the reading of scans goes on: it no longer waits 5 minutes on it, nor stops the pass.

## 0.18.0~ynh1 (2026-11-28)

- Scanned PDFs, the pages without text of other PDFs, and images can be found by meaning. Every day at the time set on the page ("Read scans", 22:00 by default), after an index run, the pages waiting go to a vision model on the desktop through Whoopy, and what it reads is indexed on the server. The desktop is woken only when a page waits.
- What the model read is kept by file content, so a Rebuild or a new embedding model never sends a page again. The model and a key allowed it only go under "Reading scans" in the config panel.

## 0.17.0~ynh2 (2026-11-27)

- The page can be moved to another domain or path with `yunohost app change-url` or the webadmin, without a reinstall.
- The config panel and README name Whoopy's speech route `froaky-speaches/`, no longer `speaches/`.

## 0.17.0~ynh1 (2026-11-27)

- `edit_file`: an agent changes one passage of a text file and keeps the rest; `write_file` takes `append` to add at the end.
- `transcribe_file` takes `save_to`: the transcript is saved to a new text file, and only its start comes back to the agent.
- `list_folder` and `find_files` show each file's time, and whether a recording is being transcribed or done.
- `transcribe_file` and `run_index` answer within 25 seconds, under the minute some MCP clients allow a call, and say that a task still going is not an error.
- A desktop that refuses the speech key or model now says so and names the model, instead of a bare 403.
- Asking `transcribe_file` for another engine while a recording is being transcribed follows that job instead of starting it again.

## 0.16.0~ynh1 (2026-11-26)

- One token opens the tools, on all the user's folders or the ones chosen under "MCP access" (formerly "Whoopy access"). The user's second token, on all the folders, is gone: the upgrade deletes it. The token shown in the panel is unchanged.
- Any MCP client on the server connects with the address and that token as Bearer; Whoopy and LiteLLM are examples of a gateway in front of it. `sudo cheruby-docs-mcp token` prints the one token, and the shell commands lose `--gateway`.
- Desktop embedding and speech name an OpenAI-compatible server on loopback, Whoopy for example, with the same settings.

## 0.15.1~ynh1 (2026-11-26)

- A word whisper cut between two parts of a transcript now reads as one word ("factures", no longer "fact ures").
- A recording transcribed again after the model is changed is transcribed with the new model, no longer given the old model's text.

## 0.15.0~ynh1 (2026-11-26)

- `transcribe_file`: an agent gets the text of a recording in the user's folders, with its times, then cleans it, saves it with `write_file` and moves the recording with `move_file`. whisper small or large-v3-turbo runs on the server; a long recording is done in parts, and a call again later gets the rest.
- The desktop's GPU can transcribe instead, through Whoopy, never, on request or always, chosen in the config panel under "Speech to text". It needs Whoopy's `speaches/...` route and a key allowed it.
- The page's new Transcribe tab does the same for a recording in a folder or one sent from the browser, up to 500 MB.
- The package now installs ffmpeg, and its memory needs grow by about 0.6 GB with whisper small, 1.2 GB with large-v3-turbo.

## 0.14.0~ynh1 (2026-11-25)

- The page's new Config tab sets the index schedule, its quiet hours and each source's "Only these files" and "Leave out". A change applies at once, with no restart. The upgrade moves them there from the config panel, into `/var/lib/cheruby-docs-mcp/settings.json`, which backups now carry.
- The tool server runs the index schedule itself, and the index timer is gone. A run missed while the server was stopped starts when it is back.
- healthchecks.io is pinged when any index run fails, and on the success of a run the schedule or Run now started. It is no longer pinged when a run starts. Keep the check's period at the schedule's.

## 0.13.1~ynh1 (2026-11-25)

- The page shows the new cherry mascot and its favicons, and its green is a darker leaf green, no longer lime.

## 0.13.0~ynh2 (2026-11-25)

- The page answered 404: its address in nginx was the last folder's path, not the app's.

## 0.13.0~ynh1 (2026-11-25)

- A page for the docs user, behind the portal: Status (index runs, servers, folders) and Search (the best passage of each file). Only that user may open it. An install from before needs a domain and a path set first: see [before upgrading](doc/PRE_UPGRADE.d/0.13.0~ynh1.md).

## 0.12.1~ynh1 (2026-11-25)

- An index run an agent asks for with `run_index` no longer pings healthchecks.io, so the check stays an alert on the scheduled runs alone. A request waiting when the timer fires is answered by the full run.
- While a run goes on, the panel's next run says "after this run", no longer that the schedule is never.

## 0.12.0~ynh1 (2026-11-25)

- `move_file`: an agent moves or renames a file or a folder within a writable folder, never replacing anything.
- A write Nextcloud refuses because the file is locked says it is, or was, open in Nextcloud's Text editor.
- The app's services reach on this server only what they use: the embedding and reranking models, Nextcloud and Whoopy, no longer its databases or other services. The Whoopy address for desktop embedding must be `http://127.0.0.1:<port>`.
- How to add the server to Whoopy since its 0.2.0~ynh5: on Whoopy's status page, as the server `docs`; a new token is given to it in Whoopy's admin page.

## 0.11.0~ynh2 (2026-11-22)

- `sudo cheruby-docs-mcp token` shows the address and the tokens, and `token --new` makes a new Whoopy token, as the panel's "New token" does. Every other command of the binary answers as `sudo cheruby-docs-mcp <command>`.
- The panel's "Whoopy token" section is now "MCP token", and its setting `mcp_token`, as in the other MCP apps here. The upgrade keeps the token as it is: Whoopy needs nothing.
- Each tool, its arguments and its limits in [MCP tools](doc/mcp.md).

## 0.11.0 (2026-11-21)

- The tool server, the indexer and their commands are one binary built for the Pi 5, in place of the Python and its virtual environment. The index is kept.
- `run_index`: an agent asks for an index run of some files, such as one it just wrote, or of all the folders, so search finds what changed. Refused in the quiet hours, past 50 files and while 20 requests wait.
- The binary answers on the shell as root: `ls`, `find`, `read`, `search`, `run-index`, `status` and `check-desktop`.

## 0.10.1 (2026-11-19)

- A redrawn logo.

## 0.10.0 (2026-11-19)

- "Run now on the desktop" in "Index runs": the passages are turned into vectors by the desktop's GPU through Whoopy, so a first index of many files no longer takes hours. Set the model as Whoopy names it and a Whoopy key under "Desktop embedding". The run checks first that the desktop's vectors agree with the server's, and goes on on the server when they do not or when Whoopy stops answering. The schedule never uses it.
- An index run stops, instead of marking each file failed, when the embedding server refuses it or holds it back.

## 0.9.1 (2026-11-18)

- Qwen3-Embedding can be picked in the panel: its two choices were unreadable and the panel refused them.

## 0.9.0 (2026-11-17)

- "Embedding model" in the config panel: EmbeddingGemma 300M (the default, as before), jina-embeddings-v5-text-nano (non-commercial use only) or Qwen3-Embedding 0.6B, each in Q8 or a smaller Q4. Only the chosen model is downloaded. A change makes the next index run read every file again; until then search matches keywords only, and says so.
- Install, upgrade and restore no longer compile llama-server on the server, about 8 minutes each: they download a release built for the Raspberry Pi 5 and pinned by its checksum. The build tools are no longer installed.
- The first index run after the upgrade reads every file again, about half an hour, since the new llama-server counts as a new model; search matches keywords only until its first results are published.

## 0.8.0 (2026-11-17)

- Search passages follow the document's headings: a short note or section stays whole, a longer one is cut at its subheadings, and each passage starts with its file name and headings. Passages are about half as long, so an agent reads less beside the answer. The first index run after the upgrade reads every file again, about half an hour, while search answers from what it has done so far.
- `read_file` shows the headings of Word and OpenDocument files as Markdown `#` lines.

## 0.7.0 (2026-11-16)

- Search orders its results by how well they answer the question, with a reranking model run on the server, and shows the best passage of each file. On the author's test queries, 9 of 9 expected documents come in the top 5, against 7 before, in about 4 seconds a search. The model, jina-reranker-v2-base-multilingual, is for non-commercial use only.
- When the reranking model does not answer, search still answers, in a rougher order, and says so.

## 0.6.2 (2026-11-16)

- "Whoopy access" is picked from the open folders instead of typed, so a mistyped label can no longer be saved.

## 0.6.1 (2026-11-16)

- An index run stuck past 6 hours now fails, so the timer starts the next one.
- A Nextcloud app password refused once is not tried again until a new one is saved: each failed login made Nextcloud hold back logins from every app on the server. When it does, the panel says so and how to clear it.
- The panel checks again whether the app can read each folder on disk; it said "could not be checked" for all of them.

## 0.6.0 (2026-11-16)

- "Writable folders" per source, and a `write_file` tool that creates or replaces a text file in them, never deletes. Never through a link, never a file with other hard links, never the last 2 GB of the disk; the panel says what a folder's group cannot change.
- A `create_folder` tool beside `write_file`.
- The index runs every hour, every 6 hours, every night, never, or on a custom cron schedule, chosen in the panel, never in the quiet hours set there; a run still going stops when they begin and the next one carries on.
- "Index runs" in the panel: how the last run ended, what the index holds, the next run, and "Run now" and "Rebuild" buttons.

## 0.5.0 (2026-11-11)

- A Nextcloud source: folders of a Nextcloud account, shares from others included, read through Nextcloud with an app password made there and pasted in the panel. The account can be another login than the user, given read-only shares.
- The panel shows, per Nextcloud folder, whether Nextcloud lets the app read it.
- The index lists again only the Nextcloud folders that changed; when Nextcloud does not answer, its passages stay and the run is reported as failed.

## 0.4.0 (2026-11-10)

- One user, chosen at install; their folders come from sources chosen in the config panel: Syncthing folders ticked from Syncthing's list, and local folders.
- "Only these files" and "Leave out" patterns per source; what they leave out cannot be listed, found, read or searched, even through a link.
- The panel shows, per folder, the files the app cannot read, and whether Syncthing ignores permissions.
- A folder just added no longer stops search until the next index run.
- The upgrade turns the old `folders` setting into the new sources.

## 0.1.0 (unreleased)

- Lists, finds by name and reads each user's folders over MCP: text, Markdown, PDF by page, Word, OpenDocument and images.
- Each user's token reaches that user's folders only; nothing is ever written.
