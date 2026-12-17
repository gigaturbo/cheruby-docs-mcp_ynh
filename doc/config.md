# Configuration

Every setting, where it is changed, and its default. Settings live in two
places, split by who may change them.

- **The config panel** (webadmin: Applications, Cheruby Docs,
  Configuration): what the app may reach. YunoHost admins only.
- **The app's page** (its Config tab): when and how the index runs. The
  app's user, applied at once with no restart.

## Install questions

| Question | Effect |
|---|---|
| Domain, path | the page's address; the path is `/docs` by default |
| User whose folders the AI agents reach | the only user whose folders open, and the only one who opens the page |

## Panel: Access

| Setting | Default | Effect |
|---|---|---|
| User | the install's | a change rebuilds the index; check the folders after it |
| Token, New token | made at install | the MCP token; New token replaces it (see [MCP tools](mcp.md)) |
| Open Syncthing folders, Open local folders, Open Nextcloud folders | off | turn each source on |
| Folders (each source) | empty | which folders; see [Folders](folders.md) |
| Writable folders (each source) | empty | where agents may write |
| Nextcloud login | the user above | the account the folders are read as |
| App password | empty | Nextcloud's app password for that login |
| Folders the token opens | empty: all | which folders the MCP token reaches |

## Panel: Index

| Setting | Default | Effect |
|---|---|---|
| Embedding model | EmbeddingGemma 300M, Q8 | what search compares meanings with; a change makes the next run read every file again, and until then search matches keywords only |
| Address (Remote server) | `http://127.0.0.1:4000` | an OpenAI-compatible server on this machine; see [Remote server](remote.md) |
| Model there, API key (Remote embedding) | empty | the embedding model on the remote server and its key |
| Vision model, API key for scans | empty | the model that reads scans; empty reads none |
| Ping healthchecks.io on index runs | off | a failed run pings `/fail`; a scheduled run or Run now pings success when it ends well |
| Ping URL of the check | empty | from the check's page, without `/start` or `/fail`; suggested period the schedule's, grace 2 hours |
| Rebuild | | the next run reads every file again |

The embedding models: EmbeddingGemma 300M, jina-embeddings-v5-text-nano
(non-commercial) and Qwen3-Embedding 0.6B, each in Q8 and a smaller, faster
Q4. Only the chosen one is downloaded.

## Panel: Speech

| Setting | Default | Effect |
|---|---|---|
| Speech model | whisper small | small does an hour of speech in about 15 minutes; large-v3-turbo takes about an hour but gets more words, punctuation and capitals right |
| Use the remote server | never | never, when an agent or the page asks, or always (locally when it fails) |
| Speech model there, API key for speech | empty | the speech model on the remote server and its key |

The speech models take about 0.6 GB of memory for small, 1.2 GB for
large-v3-turbo.

## The page's Config tab

| Setting | Default | Effect |
|---|---|---|
| Index schedule | every hour, at :20 | every hour, every 6 hours, every night at 23:20, never, or a custom schedule in cron's five fields |
| Quiet hours | `01-06` | no run starts then, and one still going stops and carries on at the next run; Run now still runs |
| Only these files, Leave out | empty | per source; see [Folders](folders.md#filters) |
| Embed on the remote server | with Run now on the remote server only | never, that, or every run (locally when the remote server fails) |
| Read scans | `0 22 * * *` | when the waiting scans go to the remote server, as a cron line; empty for never |
| Turn looping pages | Yes | a page the vision model loops on is also tried turned a quarter each way |

They are kept in `/var/lib/cheruby-docs-mcp/settings.json`, backed up with
the app.

## Backup

A backup holds the app's settings, the page's settings, the scans already
read and the transcripts. The search index is not: the first run after a
restore rebuilds it.
