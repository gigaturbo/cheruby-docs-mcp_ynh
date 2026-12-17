Cheruby Docs is installed. Its page is https://__DOMAIN____PATH__, for __DOCS_USER__ only. First steps:

1. **Open the folders**: this app's Configuration panel in the webadmin, Access tab. Turn on Syncthing, Local storage or Nextcloud, pick the folders, Save. Nothing is open until then.
2. **Index them**: on the app's page, Status tab, click "Run now". The first run reads every file and can take hours; search works on what it has done so far.
3. **Get the token** and the address:

   ```bash
   sudo cheruby-docs-mcp token
   ```

4. **Add it to an MCP client** on this server: an MCP server with that address, HTTP transport, and the token sent as `Authorization: Bearer <token>`. A client elsewhere goes through a gateway on this server that publishes the tools.
5. **Try a search** on the page's Search tab (in its Tools menu), or from the shell:

   ```bash
   sudo cheruby-docs-mcp search "the last electricity bill"
   ```

Everything else (filters, writable folders, the schedule, the remote server, the commands) is on this app's page in the webadmin, and in the [documentation](https://github.com/gigaturbo/cheruby-docs-mcp_ynh/tree/main/doc).
