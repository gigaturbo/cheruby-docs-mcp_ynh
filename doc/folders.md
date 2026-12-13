# Folders

Which folders the agents reach, which files of them, and where they may
write. Paths start with a folder's label, such as `Documents/Factures`.

## The three sources

Each source is turned on or off in the Configuration panel, Access tab. All
three are off after install.

- **Syncthing**: the folders Syncthing syncs on the server, ticked from a
  list, each under its Syncthing label. An empty list opens them all.
- **Local storage**: any folder on disk, one per line as `<Label>=<path>`.
  The label is the name agents see: letters, digits, `_ . -` and no space.
- **Nextcloud**: folders of one Nextcloud account, shares included, one per
  line as `<Label>=<folder in the account>`, `/` for all of it. Empty opens
  the whole account as `Nextcloud`.

Under each source, the panel shows which folders hold files the app cannot
read.

## Reading a folder on disk

The app reads a Syncthing or local folder through the folder's group, so its
files must be group-readable. Each file the app cannot read is counted under
its source in the panel.

## Nextcloud's login

Nextcloud's folders are read through Nextcloud, with an app password:

1. In Nextcloud, as the account: Personal settings, Security, Devices &
   sessions, Create new app password, named Cheruby Docs.
2. Paste it in the panel's "App password". Empty keeps the saved one.

An app password can also change and delete files. To keep the app from
changing anything, give another login that holds read-only shares of the
folders. Revoke the password in Nextcloud to cut the app off.

## Which folders the token opens

"Folders the token opens", on the Access tab, lists the folders the MCP
token reaches. Empty opens them all. Search keeps to them too.

## Filters

On the app's page, Config tab, per source: "Only these files" and "Leave
out", patterns such as `*.pdf`, `Archives` or `Documents/Old`. What they
leave out cannot be listed, found, read or searched. A change applies at
once.

## Writable folders

"Writable folders", per source on the Access tab, lists the labels of the
folders where agents may create, replace, edit and move text files (see
[Writing tools](write.md)). Nothing is ever deleted.

| Source | Needs | The old version |
|---|---|---|
| Syncthing | not a receive-only folder | goes to every device; kept only on those with File Versioning on |
| Local storage | the folder's files changeable by its group; the panel says where they are not | not kept |
| Nextcloud | a login allowed to change the folder | kept by Nextcloud |

The multimedia and backup shares always stay read-only.
