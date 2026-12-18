# Remote server

An optional remote AI server takes the slow work: any OpenAI-compatible
server, on the local network or in the cloud. Reading scans needs one;
embedding and speech run locally without it.

The app reaches nothing but this machine, so it talks to the remote server
through an address here, such as an AI gateway in front of it
([Whoopy](https://github.com/gigaturbo/whoopy_ynh), for example). Set that
address once: Configuration panel, Index tab, "Remote server"
(`http://127.0.0.1:4000` by default).

Embedding, reading scans and speech each use their own model there and a key
allowed that model only. Give each model as that server names it, best an
alias kept for that job, such as `docs-ocr`.

## Embedding a first index

A first index of many files takes hours locally. "Run now on the remote
server", on the page's Status tab, reads the files locally but has the remote
server turn the passages into vectors.

- **Set it up**: Index tab, "Remote embedding": the embedding model chosen
  above, as the remote server names it, and its key.
- **The vectors must agree**: search still turns each question into a vector
  locally, so the run first embeds about 20 passages both ways and stays
  local unless they agree. Check it without a run:

  ```bash
  sudo cheruby-docs-mcp check-remote
  ```

- **When the remote server stops answering**, the run carries on locally.

"Embed on the remote server", on the page's Config tab, can send every run
there too. A run with nothing new never wakes the remote server, one with new
files does, and a `run_index` of a few files stays local.

## Reading scans

Scanned PDFs, the pages without text of other PDFs, and images become
searchable once a vision model reads them.

- **Set it up**: Index tab, "Reading scans": the vision model and its key.
- **When**: at the time set on the page's Config tab (every day at 22:00 by
  default), after an index run, or at once with "Read scans now" on the
  Status tab. The remote server is woken only when a page waits.
- **Once only**: what is read is kept, and backed up with the app, so a
  Rebuild or a new embedding model never sends a page again.
- **Looping pages**: a page the model repeats itself on is read again with a
  penalty on repeating and, with "Turn looping pages" on Yes, turned a
  quarter each way, which reads a page photographed sideways.

## Speech

Speech tab, "Use the remote server": never (the default), when an agent or
the page asks for it, or always, locally when the remote server fails. Give
the speech model there, such as `docs-transcribe`, and its key.

A remote server that does not wake, or stops answering, for three minutes
leaves the rest of the recording to be done locally.
