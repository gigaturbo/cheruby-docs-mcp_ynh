Cheruby Docs lets __DOCS_USER__'s AI agents list, find, read and search by meaning their folders, and write text files in the folders marked writable. Its page is https://__DOMAIN____PATH__, for that user only.

## Where each setting lives

| What | Where | Who |
|---|---|---|
| The user, the folders of each source, the writable folders, the MCP token and the folders it opens | this app's Configuration panel, Access tab | YunoHost admins |
| The embedding model, the remote server and its models and keys, monitoring, Rebuild | Configuration panel, Index tab | YunoHost admins |
| The local speech model, when speech goes to the remote server | Configuration panel, Speech tab | YunoHost admins |
| The index schedule, the quiet hours, the filters, where index runs embed, when scans are read | https://__DOMAIN____PATH__, Config tab | the app's user |

See the [configuration](https://github.com/gigaturbo/cheruby-docs-mcp_ynh/blob/main/doc/config.md) for every setting and its default.

## The MCP token

One token opens the tools. Show it with the address:

```bash
sudo cheruby-docs-mcp token
```

Replace it, here or with the panel's "New token". The old one stops working at once: give the new one to every client.

```bash
sudo cheruby-docs-mcp token --new
```

## Everyday commands

How the index runs went, as the page shows them:

```bash
sudo cheruby-docs-mcp status
```

Ask for an index run of some files, or of everything:

```bash
sudo cheruby-docs-mcp run-index [<path>...]
```

The tools from the shell, on the token's folders, as the service sees them:

```bash
sudo cheruby-docs-mcp ls [<folder>]
sudo cheruby-docs-mcp find <words> [--path <folder>]
sudo cheruby-docs-mcp read <file> [--page 1] [--pages 5] [--offset 0] [--max-chars 8000]
sudo cheruby-docs-mcp search "<question>" [--path <folder>] [--after <day>] [--before <day>] [--limit 8]
```

Whether the remote server's vectors agree with the local ones, without starting a run:

```bash
sudo cheruby-docs-mcp check-remote
```

Read the logs of the tool server and of the index runs:

```bash
sudo journalctl -u cheruby-docs-mcp -u cheruby-docs-mcp-index --since "1 hour ago"
```

## More

- [MCP tools](https://github.com/gigaturbo/cheruby-docs-mcp_ynh/blob/main/doc/mcp.md): connecting a client, each tool and its limits
- [Folders](https://github.com/gigaturbo/cheruby-docs-mcp_ynh/blob/main/doc/folders.md): the sources, filters and writable folders
- [Remote server](https://github.com/gigaturbo/cheruby-docs-mcp_ynh/blob/main/doc/remote.md): embedding, scans and speech on another machine's GPU
