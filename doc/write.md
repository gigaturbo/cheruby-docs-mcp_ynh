# Writing tools

The four tools that change files, offered only when a folder is marked
writable (see [Folders](folders.md)). None deletes a file or a folder, and
none writes into the last 2 GB of the disk.

## write_file

Creates a text file, with its missing folders, replaces one whole, or adds
to its end, in a writable folder.

| Argument | Default | Effect |
|---|---|---|
| `path` | required | Such as `Notes/Recettes/pain.md`. Text files only (`.md`, `.txt`, `.csv`...). |
| `content` | required | The whole new text of the file, UTF-8, or with `append` the text to add. 2 MB at most. |
| `append` | false | Adds `content` at the end, on a line of its own, and keeps the rest; creates the file when there is none. |

## edit_file

Changes one part of a text file in a writable folder and keeps the rest,
so an agent adding a line to a long file does not have to write it all
again, and cannot drop what it did not copy. The file is read, then
written whole: two agents changing one file at the same moment may lose
one change.

| Argument | Default | Effect |
|---|---|---|
| `path` | required | Such as `Notes/Recettes/pain.md`. |
| `old` | required | The text to replace, as `read_file` gave it. It must be in the file once; text found twice or not at all is refused, saying which. |
| `new` | required | The text to put in its place; empty removes it. |

Small models often copy text a little wrong, so an `old` not found as it is
is looked for again, ignoring first the spaces at line ends, then those at
line starts too, then the quote styles (`’` for `'`, `« »` for `"`) and
no-break spaces. Each step still needs one place only, and the answer says
which step found it. An `old` holding the whole file replaces it, with a
reminder to send only the lines that change.

The answer names the lines changed and shows them as they now read, the
middle of a long change left out, so the agent can check what it did. A
refusal opens with "Not changed:". When `old` is not found, it says how far
`old`'s lines match the file and quotes the line where they part, or says
that `old`'s first line is in no line of the file.

## create_folder

Creates a folder, with those above it, in a writable folder. A folder that
exists already is left as it is.

| Argument | Default | Effect |
|---|---|---|
| `path` | required | Such as `Notes/Recettes/Pains`. |

## move_file

Moves or renames a file or a folder, of any kind, within one writable
folder. Never replaces what is at the new place, never moves a link, never
a folder into itself. A folder whose files the folder's filters would judge
otherwise at its new place is not moved; move its files instead. In
Nextcloud, nothing moves into or out of a folder shared from another
account. Search finds it under its new name after the next index run.

| Argument | Default | Effect |
|---|---|---|
| `source` | required | Such as `Notes/brouillon.md`. |
| `destination` | required | Its new path in the same folder, such as `Notes/Recettes/pain.md`. The folder it goes in must exist (`create_folder`). |
