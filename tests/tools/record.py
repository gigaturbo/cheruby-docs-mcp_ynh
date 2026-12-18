#!/usr/bin/env python3
"""The project's own record still agrees with itself. Run from the repository
root, as a tier-1 check:

    python3 -I tests/tools/record.py

- **Versions**, in a YunoHost package (a `manifest.toml` at the root): the
  newest `CHANGELOG.md` section, `## Unreleased` aside, is headed by the
  manifest's version, and README's `## Latest release` names its `X.Y.Z`.
- **Links**: every relative link in `README.md`, `CLAUDE.md` and `doc/**.md`
  leads to a file or folder that exists. Fenced code is skipped.
- **Layout**: every path in backticks in `CLAUDE.md`'s `## Layout` section
  exists, read from the root or from one of the folders the section names
  (`src/main.rs` under `app/`). Only a word holding a `/` counts as a path;
  one starting with `/` or `~` is on the server, not in the repository.

Prints one line per problem and exits 1 if there is any.
"""

import glob
import os
import re
import sys
import tomllib
from urllib.parse import unquote

problems = []


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


def section(text, title):
    """The body of the `## <title>` section, or None."""
    m = re.search(rf"^## {re.escape(title)}\s*$(.*?)(?=^## |\Z)", text, re.M | re.S | re.I)
    return m.group(1) if m else None


def without_fences(text):
    return re.sub(r"^```.*?^```", "", text, flags=re.M | re.S)


# Versions
if os.path.isfile("manifest.toml"):
    with open("manifest.toml", "rb") as f:
        version = tomllib.load(f)["version"]
    app_version = version.split("~")[0]
    headings = [h for h in re.findall(r"^## (\S+)", read("CHANGELOG.md"), re.M)
                if h.lower() != "unreleased"]
    if not headings or headings[0] != version:
        problems.append(f"CHANGELOG.md: newest section {headings[0] if headings else 'missing'}, "
                        f"the manifest says {version}")
    latest = section(read("README.md"), "Latest release")
    if latest is None:
        problems.append("README.md: no '## Latest release' section")
    elif not re.search(rf"\*\*v?{re.escape(app_version)}\*\*", latest):
        found = re.search(r"\*\*(.+?)\*\*", latest)
        problems.append(f"README.md: Latest release names {found.group(1) if found else 'nothing'}, "
                        f"the manifest says {app_version}")

# Links
docs = [p for p in ["README.md", "CLAUDE.md"] if os.path.isfile(p)]
docs += sorted(glob.glob("doc/**/*.md", recursive=True))
for doc in docs:
    for target in re.findall(r"\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)", without_fences(read(doc))):
        if re.match(r"[a-z][a-z0-9+.-]*:", target, re.I) or target.startswith("#"):
            continue
        path = unquote(target.split("#")[0])
        if not os.path.exists(os.path.join(os.path.dirname(doc), path)):
            problems.append(f"{doc}: link to {target}, which does not exist")

# Layout
layout = section(read("CLAUDE.md"), "Layout") if os.path.isfile("CLAUDE.md") else None
if layout:
    words = [w for w in re.findall(r"`([^`\s]+)`", layout)
             if "/" in w and not w.startswith(("/", "~", "<"))]
    bases = [""] + [w for w in words if w.endswith("/") and os.path.isdir(w)]
    for word in words:
        if not any(glob.glob(os.path.join(base, word)) for base in bases):
            problems.append(f"CLAUDE.md: Layout names {word}, which does not exist")

for p in problems:
    print(p)
print(f"{len(problems)} problem(s) in the record" if problems else "the record agrees with itself")
sys.exit(1 if problems else 0)
