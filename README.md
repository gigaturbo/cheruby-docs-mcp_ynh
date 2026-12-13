<p align="center"><img src="doc/logo.svg" width="160" alt="Cheruby Docs"></p>

# Cheruby Docs for YunoHost

MCP tools that let AI agents list, find, read and search by meaning one
user's folders on the server, and write text files in the folders marked
writable. Any MCP client on the server connects with one token, directly or
through an MCP gateway.

## Tools

- `list_folder`, `find_files`, `read_file`: a folder's content, files by
  name, and one file: text, PDF by page, images as pictures, Word, Excel,
  PowerPoint, OpenDocument, EPUB and saved emails.
- `search_documents`: the best passage of each matching file, by meaning
  and keywords, from an index refreshed on the schedule chosen in the panel.
- `write_file`, `edit_file`, `create_folder`, `move_file`: a text file or a
  folder, made, replaced, added to, changed in one place, moved or renamed in
  a folder marked writable, never a delete.
- `run_index`: an index run of some files or of everything, so search finds
  what changed.
- `transcribe_file`: the text of a recording, with its times, transcribed
  locally or on a remote server's GPU.

Each tool, its arguments and its limits: [MCP tools](doc/mcp.md).

## The page

The user chosen at install, and only them, opens the app's page through the
portal:

- **Status**: how the last index run went and what the index holds, whether
  the embedding and ranking servers answer, and which folders can be read
  or written. "Run now" starts a run at once, even in the quiet hours,
  "Run now on the remote server" has the remote server embed it, and "Read scans now"
  follows the run with the reading of the waiting scans.
- **Search**: the same search as `search_documents`, the best passage of
  each file.
- **Transcribe**: a recording from a folder, or sent from the browser, made
  into text to copy or download.

Paths start with a folder's label, such as `Documents/Factures`.

## Install

The install asks for one user. The rest is in the config panel, in three
tabs: Access (the user, the MCP token, the folders), Index (the embedding
model, the remote server, reading scans, monitoring, Rebuild) and Speech.

The folders come from three sources, each turned on or off:

- **Syncthing**: the folders Syncthing syncs on the server, ticked from a list
  (empty opens them all), each under its Syncthing label.
- **Local storage**: any folder, one per line as `<Label>=<path>`.
- **Nextcloud**: folders of a Nextcloud account, shares included, one per
  line as `<Label>=<folder in the account>` (empty opens all of it). They are
  read through Nextcloud with an app password made in Nextcloud (Settings,
  Security) and pasted in the panel. An app password can also change files:
  give another login, holding read-only shares of the folders, to keep the
  app from changing anything.

Under each source, the panel shows which folders hold files the app cannot
read. Which files of a source the agents see is set on the app's page (below).

"Writable folders", per source, lists the folders the agents may write in.
A change to a Syncthing folder goes to every device, and its old content
survives only on the devices with File Versioning on; a receive-only folder
stays read-only. A folder on disk needs its files changeable by its group,
and the panel says which are not. The multimedia and backup shares always
stay read-only. A Nextcloud folder needs a
login allowed to change it; Nextcloud keeps the old versions.

"Rebuild" makes the next run read every file again. "Index monitoring" pings a healthchecks.io check when
any run fails, and on the success of a run the schedule or Run now started,
so a check with the schedule's period alerts when runs stop.

## The page

The app's page, at its domain and path behind the portal, opens for the
docs user only. Status shows the index runs and, apart, the reading of
scans with its next time, then the servers and the folders;
Search finds documents as the agents' search does. Config holds what does
not confine the app, applied at once with no restart:

- **Index schedule**: every hour, every 6 hours, every night, never, or a
  custom schedule in cron's five fields, and never in the quiet hours (01 to
  06 by default, around the backups): no run starts then, and one still
  going stops and carries on at the next run.
- **Filters**: per source, "Only these files" and "Leave out" patterns, such
  as `*.pdf`, `Archives` or `Documents/Old`. What they leave out cannot be
  listed, found, read or searched.
- **Embed on the remote server**: never, with "Run now on the remote server"
  only (the default), or every run, done locally when the remote server fails.
  See below.
- **Read scans**: when the waiting scans go to the remote server, as a cron line.
- **Turn looping pages**: when the vision model repeats itself on a page, it
  is read again with a penalty on repeating; with Yes (the default), also
  turned a quarter each way, which reads a page photographed sideways.

Status starts a run: "Run now", "Run now on the remote server", and "Read scans now".

They are kept in `/var/lib/cheruby-docs-mcp/settings.json`, backed up with
the app.

"Embedding model" picks what search compares meanings with: EmbeddingGemma
300M (the default), jina-embeddings-v5-text-nano or Qwen3-Embedding 0.6B,
each in a Q8 and a smaller Q4. Only the chosen one is downloaded. A change
makes the next run read every file again; until then search matches
keywords only.

"Remote server", on the Index tab, is the address of an OpenAI-compatible
server on this one (an AI gateway, for example) that reaches another
machine's GPU. Embedding, reading scans and speech each go through it with
their own model and a key allowed that model only.

"Run now on the remote server", on the page's Status tab, is for a first
index of many files, which takes hours locally. It reads the files locally
but has the remote server turn the passages into vectors. Under "Remote
embedding", give the model as that server names it and a key. Search still
turns each question into a vector locally, so the run first does about 20
passages both ways and stays local unless they agree. When the remote
server stops answering, the run carries on locally. "Embed on the remote
server" on the app's page can send every run there too: a run with nothing
new never wakes the remote server, one with new files does, and a
`run_index` of a few files stays local.

"Reading scans" makes scanned PDFs, the pages without text of other PDFs,
and images searchable. Every day at the time set on the app's page (22:00
by default), after an index run, the pages waiting go to a vision model on
the remote server, and what it reads is indexed locally.
Give the model as that server names it, best an alias kept for this job
such as `docs-ocr`, and a key allowed that model only. The remote server is woken only when a page waits, and what is read is
kept, so a Rebuild or a new embedding model never sends a page again. What
was read and the transcripts are backed up with the app; the search index
is not, and the first run after a restore rebuilds it.

The Speech tab picks whisper small (the default), which does an hour of
speech in about 15 minutes on the Pi 5, or large-v3-turbo, which takes
about an hour for an hour but gets the punctuation, the capitals and more
of the words right. Both come
from whisper.cpp, built for the Pi 5 by this repository, with Silero VAD to
skip the silences; ffmpeg decodes the recordings. "Use the remote server"
lets transcriptions go to the remote server's GPU, never, on request or
always: give the speech model as it names it (an alias such as
`docs-transcribe`) and a key allowed that model only. A remote server that
does not wake within three minutes leaves the rest to be done locally. The models take about
0.6 GB of memory for small and 1.2 GB for large-v3-turbo.

The server listens on `http://127.0.0.1:<port>/mcp` (Streamable HTTP).
It is one binary, built for the Pi 5 from `cheruby-docs/` in this
repository and downloaded at install, with PDFium to read PDFs.

One token opens it, shown in the config panel under "MCP token" with the
address beside it, and by `sudo cheruby-docs-mcp token`. A client sends it
as `Authorization: Bearer <token>`. It opens all the folders, or the ones
listed under "Folders the token opens", and search keeps to them. A client elsewhere goes
through a gateway on this server that publishes the tools: add the address
and the token there as an MCP server.
"New token", or `sudo cheruby-docs-mcp token --new`, replaces it; give the
new one to every client.

Search orders its results with jina-reranker-v2-base-multilingual, which
the install downloads from Hugging Face. Its licence, CC-BY-NC-4.0, allows
non-commercial use only, as does jina-embeddings-v5-text-nano's. When it does not answer, search still works, in a
rougher order.

The service joins each folder's group to read the folders on disk, so their
files must be group-readable. It sees the folders read-only, but for the
writable ones. Everything else on the server stays hidden from it, and it
can reach nothing but loopback.

## Commands

As root, `sudo cheruby-docs-mcp <command>`, with the app's own settings.
Each command that does what a tool does is named beside it.

- **`token [--new]`**: the address and the token; `--new` makes a new
  one, as the panel's "New token" does.
- **`ls`, `find`, `read`, `search`**: `list_folder`, `find_files`,
  `read_file` and `search_documents`, on the token's folders. They first
  drop root for the app's
  user and its folders' groups, as the service runs.
- **`run-index [path...]`**: asks for an index run, as `run_index` does.
- **`status`**: the index runs, as the panel shows them.
- **`check-remote`**: whether the remote server's vectors agree with the
  local ones, without starting a run.
