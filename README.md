<p align="center"><img src="doc/logo.svg" width="160" alt="Cheruby Docs"></p>

# Cheruby Docs, MCP tools on your folders for YunoHost

Lets one user's AI agents list, find, read and search by meaning that user's
folders on the server, and write text files where the user allows. Any MCP
client on the server connects with one token, directly or through a gateway.

## Features

- **Reads most documents**: text, PDF by page, images as pictures, Word,
  Excel, PowerPoint, OpenDocument, EPUB and saved emails.
- **Search by meaning and by keywords**, from an index refreshed on a
  schedule, never in the quiet hours.
- **Three sources**: the folders Syncthing syncs, any folder on disk, and
  Nextcloud folders, each with its own filters.
- **Writes only where allowed**: text files in the folders marked writable,
  never a delete.
- **Scans read, recordings transcribed**: scanned pages become searchable,
  and a recording becomes text with its times.
- **Optional remote GPU**: an OpenAI-compatible server on this machine (an AI
  gateway) can take the embedding, the scans and the speech.
- **A page behind the portal**: the index runs, a search, transcriptions and
  the schedule, for that user only.
- **Confined**: read-only but for the writable folders, loopback only, its
  code owned by root.

## Install

Needs YunoHost 12.1 or later on a Raspberry Pi 5 (arm64), about 2.7 GB of
disk and 4 GB of memory, and network access during install, upgrade and
restore. The remote work needs an OpenAI-compatible server reachable on this
machine.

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
- [Remote server](doc/remote.md): embedding, scans and speech on another machine's GPU
- [Security](doc/security.md): how the app is confined

## Latest release

**0.22.0~ynh3** (2026-12-13). See the [changelog](CHANGELOG.md) for what changed.

## License

MIT, see [LICENSE](LICENSE). The reranker (jina-reranker-v2) and the
jina-embeddings-v5-text-nano model are CC-BY-NC-4.0: non-commercial use only.
