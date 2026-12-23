# CLAUDE.md

A YunoHost package for an MCP tool server that lets one user's AI agents
list, find, read and search by meaning that user's folders, and
write text files in those marked writable. Any MCP client on the server
connects with one token, directly or through an MCP gateway.
The folders come from sources (Syncthing, local storage, Nextcloud) chosen
in the config panel.

The host's own `CLAUDE.md` still applies, and its rules win: installing or
upgrading this app touches a running service, so ask first. Durable
constraints, and this server's part of each manual check, are in the
`cheruby-docs-mcp-kb` skill.

## Layout

- `cheruby-docs/`: the tool server, the indexer and their commands, one
  Rust binary. `serve.rs` the MCP server, `tools.rs` the tools, `index.rs`
  the indexer and the index format, `folders.rs` and `nextcloud.rs` the
  folders and their filters, `text.rs` and `passages.rs` the text inside a
  file and how it is cut, `embed.rs` the embedding and reranking servers.
- `cheruby-docs/src/tools/`: a file per tool family, `search.rs`,
  `writing.rs`, `transcription.rs` and `run_index.rs`, each with its own
  manual check. `tools.rs` keeps listing, reading and what families share,
  the path rules first.
- `cheruby-docs/.cargo/config.toml`: cargo builds into
  `../cheruby-docs-mcp-target`, beside the repository, so an upgrade from it
  does not copy the build. Run cargo from `cheruby-docs/`, where this file is
  read.
- `cheruby-docs/src/web.rs`, `cheruby-docs/assets/`: the page (Status,
  Search), a static `index.html` and a JSON API, served by the tool server
  on its own port; `conf/nginx.conf` puts it behind the portal.
- `conf/systemd.service`, `embed.service`, `rerank.service`, `index.service`,
  `index.timer`, `index.path`: the sandboxed units.
- `config_panel.toml`, `scripts/config`: the sources, the index schedule
  and its runs, health pings and the MCP token (`main.mcp`, setting
  `mcp_token`, the token an MCP client presents, and `main.access`, the
  folders it opens).
- `conf/cheruby-docs-mcp`: the app's command, linked in `/usr/local/bin`:
  `token [--new]` itself, the read and status commands passed to the binary; `serve` and `index` refused.
- `manifest.toml`, `scripts/`: packaging format 2, helpers 2.1. Shared steps
  in `scripts/_common.sh`.
- `build/llama-server.sh`, `.github/workflows/llama-server.yml`: build
  llama-server for the Pi 5 and publish it as the release the manifest pins.
- `doc/`: the user manual. `POST_INSTALL.md` (the first steps) and
  `ADMIN.md` are shown by the webadmin, filled with the app's settings;
  the lower-case pages are linked from the README.
- `tests/eval_search.py`: scores search on a running server against
  a private set of queries, in `~/.config/cheruby-docs-mcp/` (the check
  `search-quality`). `tests/trace_search.py` replays search on a copy of
  the index and shows the stage where each expected file is lost.
- `tests/check_server.py`: the offline check, on throwaway folders, with a
  stand-in embedding server and a stand-in Nextcloud.
- `tests/checks.toml`: every check, its tier and the files it covers.
  `tests/manual.md`: the tier-4 recipes. `tests/tools/`: a copy of the
  shared checks runner, kept equal by the check `tools`.
  `tests/check_units.py` reads the units; `tests/live/` checks the installed
  app (the sandbox, the MCP token, the portal), with what they share in
  `tests/live/_live.py`.

## Architecture

- **Four units, one user** `cheruby-docs-mcp`, all on loopback:
  - `cheruby-docs-mcp.service`, the tool server (`cheruby-docs serve`).
    One token opens it, made in the config panel: one user, all or some of
    their folders. The same process serves the page on port setting
    `port_page`, for the docs user only, with nginx's `X-Panel-Token`.
  - `cheruby-docs-mcp-embed.service`, llama-server (a pinned release, built
    for the Pi 5 by the repository's workflow), with the embedding model chosen in the panel: EmbeddingGemma
    300M (default), jina-embeddings-v5-text-nano or Qwen3-Embedding 0.6B,
    each Q8 or Q4.
  - `cheruby-docs-mcp-rerank.service`, the same llama-server with
    jina-reranker-v2 (non-commercial licence): it orders search results.
  - `cheruby-docs-mcp-index.service` (`cheruby-docs index`), run by its
    timer on the schedule chosen in the panel, by "Run now", or by its path
    unit for the requests `run_index` leaves in `requests/`: walks the
    folders, updates the user's search index and writes
    `<user>.status.json` for the panel.
- **Code and secrets** in `/var/www/cheruby-docs-mcp`, root-owned, group
  read-only: `bin/cheruby-docs`, `bin/cheruby-docs-mcp`, `bin/llama-server`, `pdfium/`, `model/`,
  `folders.json` (the folders and their filters), `docs.env` (root 600, the
  tokens) and `index.env` (root 600, no MCP token). Both hold the Nextcloud app
  password when a folder is in Nextcloud.
- **The index is the only state**, one SQLite file for the user in
  `/home/yunohost.app/cheruby-docs-mcp`, rebuilt from the folders, never
  backed up. Beside it, `<user>.ocr.sqlite` and `transcripts/` are backed up
  and survive install and restore: they cost GPU hours. Its `requests/` folder is the one place there the tool server
  writes. The settings are the rest: `docs_user`, each source's
  `<source>_enabled`, `_folders`, `_only` and `_skip`,
  `<source>_writable`, `nextcloud_account`, `nextcloud_password`,
  `index_schedule`, `index_calendar`, `index_quiet`, `embed_model`, `remote_*`, `mcp_token`, `panel_token`, `mcp_folders`, `domain` and `path`; configure renders `folders.json`, the
  env files and the units from them.
- **"Run now on the remote server"** has an OpenAI-compatible server on
  loopback (an AI gateway to a GPU machine) embed one run's
  passages, after checking its vectors agree with the local ones; the timer
  never does. The key is pasted in the panel and goes to `index.env` only.
- **The token opens the user's folders**, and the unit joins each folder's group to
  read it, and to change it when it is writable and mounted read-write,
  with everything else those groups could read hidden. Nextcloud's folders
  are read and written through Nextcloud over loopback, never on disk.

## Commands

The checks run themselves: tier 1 before each commit, tier 2 before each
push (`.githooks/`), tier 3 after each install or upgrade (a Claude Code hook
on this machine). By hand, from the repository root:

```bash
git config core.hooksPath .githooks          # once per clone
uv venv .venv --python /usr/bin/python3 && uv pip install --python .venv/bin/python httpx
python3 tests/tools/checks.py status
python3 tests/tools/checks.py run --stale
python3 tests/tools/checks.py why <check>   # what made it due
python3 tests/tools/checks.py run mcp-token-rotate --allow-disruptive
python3 tests/tools/checks.py pass <check> "<result line>"
```

Tier 3 needs passwordless sudo and the YunoHost user `portaltest`, whose
password is in `/root/.config/portal-test/password`. `search-quality` needs
the queries in `~/.config/cheruby-docs-mcp/search-queries.json` and a
finished index run.

The offline check loads PDFium from `../cheruby-docs-mcp-target/pdfium/`: unpack
the manifest's `pdfium` source there once.

A new binary: bump `version` in `cheruby-docs/Cargo.toml`, build it with
`RUSTFLAGS="--remap-path-prefix=$HOME=~" cargo build --release` (otherwise
the source paths in panic messages name the home folder), check that
`strings` finds no `/home/` in it, publish `../cheruby-docs-mcp-target/release/cheruby-docs` as the asset
`cheruby-docs-aarch64-linux` of a release `cheruby-docs-<version>`, then put
its url and `sha256sum` in the manifest. The toolchain is rustup's, pinned
by `cheruby-docs/rust-toolchain.toml`.

## Packaging

The version is the `cheruby-docs/` crate's, then `~ynhN` for packaging
changes. The whole repository ships except `CLAUDE.md` and `BACKLOG.md`.
Backup holds the unit, the page's settings, the OCR cache and the
transcripts; the folders and tokens travel in the app settings.
Restore fetches the binary, PDFium, llama-server and the models again, so it
needs the network; the timer rebuilds the index.
