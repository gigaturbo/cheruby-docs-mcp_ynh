# Security

What keeps a misled agent, or a leaked token, from doing more than the
folders allow.

- **Read-only but for the writable folders**: the service sees the folders
  read-only, except those marked writable, and never deletes a file.
- **Only the user's folders**: the service joins each folder's group to read
  it. Everything else on the server, Nextcloud's own files included, stays
  hidden from it.
- **Loopback only**: the tools answer on this server only, and the app
  reaches nothing but loopback. A client elsewhere goes through a gateway.
- **One token, all or some folders**: without it every request gets 401.
  Search keeps to the folders it opens.
- **Code owned by root**, readable by the app. The tokens and keys sit in
  root-only files, read by systemd before it drops privileges.
- **Each remote key allows one model**: the embedding, scans and speech keys
  are separate, and only the units that need one hold it.
- **Tokens stay out of the logs**: they are made and replaced without being
  traced in YunoHost's logs.
- **The page is for the app's user only**, behind the YunoHost portal.
- **Pinned downloads**: the tool server, llama-server, whisper-server, PDFium
  and the models are checked against the sha256 in the manifest.
