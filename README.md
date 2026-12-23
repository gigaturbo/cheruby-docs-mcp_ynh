<p align="center"><img src="doc/logo.svg" width="160" alt="Cheruby Docs"></p>

# Cheruby Docs, MCP tools on your folders for YunoHost

Lets one user's AI agents list, find, read and search by meaning that user's
folders on the server, and write text files where the user allows. Any MCP
client on the server connects with one token, directly or through a gateway.

## Features

### MCP tools

What an agent can do, with one token, on the folders it opens:

- **Browse and find**: `list_folder` lists a folder, `find_files` finds
  files by name.
- **Read**: `read_file` reads text, PDF by page, Word, Excel, PowerPoint,
  OpenDocument, EPUB and saved emails, and returns images as pictures.
- **Search by meaning**: `search_documents` finds the best passage of each
  matching file for a question in plain words, in any language the models
  know, with its page and date. Filters by folder and by date.
- **Write**: `write_file`, `edit_file`, `create_folder` and `move_file` in
  the folders marked writable, text files only, never a delete.
- **Refresh the index**: `run_index` indexes a file just written, or
  everything.
- **Transcribe**: `transcribe_file` turns a recording into text with its
  times. Transcripts are not added to the search.

### The app

- **Folder access**: the folders Syncthing syncs, any folder on disk, and
  Nextcloud folders, each with its own filters. Read-only, but for the
  folders marked writable.
- **Semantic search, run on this server**: each file is cut into passages
  under its headings, and an embedding model (EmbeddingGemma 300M by
  default, or jina-embeddings-v5-text-nano or Qwen3-Embedding 0.6B) turns
  each one into a vector. A question is matched by meaning on those vectors
  and by keywords, in any form of the word in French or English, the two
  lists are merged, and a reranking model (jina-reranker-v2) reorders the
  best passages by how well they answer it, with their merged order still
  counting.
- **An index kept up to date**: on a schedule, never in the quiet hours, it
  reads only what changed. A first index can be embedded on the remote
  backend, which takes minutes instead of hours.
- **Scans made searchable**: on a schedule, a vision model reads scanned PDFs
  and images, which then come up in search.
- **Speech to text** with whisper on this server, for an agent or on the
  page's Transcribe tab, which also takes a recording sent from the browser.
- **An optional remote AI backend**: any OpenAI-compatible server, on the
  local network or in the cloud, can take the indexing, the scans and the
  transcriptions. Scans need one; the rest runs on this server without it.
  The app reaches it through an address on this machine, such as the
  [Whoopy](https://github.com/gigaturbo/whoopy_ynh) gateway.
- **Configured in two places**: YunoHost's config panel for what the app may
  reach (folders, token, models, backend), and its own page behind the
  portal, for the user chosen at install, for the schedule, the filters,
  the index runs, a search and transcriptions.
- **Confined**: loopback only, its code owned by root, tokens kept out of
  the logs.

## Install

Needs YunoHost 12.1 or later on a Raspberry Pi 5 (arm64), about 2.7 GB of
disk and 4 GB of memory, and network access during install, upgrade and
restore. The remote AI server is optional; the app reaches it through an
address on this machine (`http://127.0.0.1:4000` by default), such as an AI
gateway.

```bash
sudo yunohost app install https://github.com/gigaturbo/cheruby-docs-mcp_ynh
```

Then follow the [first steps](doc/POST_INSTALL.md), also shown at the end of
the install.

## Usage

Add an MCP server to the client, with the address and token this prints:

```bash
sudo cheruby-docs-mcp token
```

The client sends it as `Authorization: Bearer <token>` to
`http://127.0.0.1:<port>/mcp` (Streamable HTTP). The same search from a shell:

```bash
sudo cheruby-docs-mcp search "the last electricity bill"
```

## Documentation

- [First steps](doc/POST_INSTALL.md): from a fresh install to a first search
- [Administration](doc/ADMIN.md): where each setting lives, the token, everyday commands
- [MCP tools](doc/mcp.md): connecting, each tool, its arguments and limits
- [Writing tools](doc/write.md): writing, editing and moving files
- [Folders](doc/folders.md): the three sources, filters and writable folders
- [Configuration](doc/config.md): every setting and its default
- [Remote server](doc/remote.md): scans, embedding and speech on a remote AI server
- [Security](doc/security.md): how the app is confined

## Latest release

**0.24.0** (2026-12-23). See the [changelog](CHANGELOG.md) for what changed.

## License

MIT, see [LICENSE](LICENSE). The reranker (jina-reranker-v2) and the
jina-embeddings-v5-text-nano model are CC-BY-NC-4.0: non-commercial use only.
