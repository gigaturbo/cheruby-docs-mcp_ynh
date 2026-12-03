"""Static check of the systemd units in conf/, before they are rendered.
Run from the project root:

    python3 -I tests/check_units.py

Pins what systemd-analyze does not catch:

* BindPaths= and BindReadOnlyPaths= fill one list, and an empty assignment
  empties it. A line made only of folder-list placeholders can render empty
  (no writable folder, say), so it must be the first Bind line of its unit,
  or it drops every mount before it and the service cannot start.
* Every unit that runs as the app's user is held to IPv4 loopback
  (IPAddressAllow=127.0.0.0/8, IPAddressDeny=any): `::1` and the network
  are refused inside the unit, which no probe from outside its cgroup sees.

Prints one line per check and exits 1 if any fails.
"""

import glob
import re
import sys

PLACEHOLDER = re.compile(r"__[A-Z_]+__")
# Rendered from settings that always hold a path; every other placeholder
# (the folder lists) may render empty.
ALWAYS_SET = {"__APP__", "__INSTALL_DIR__", "__DATA_DIR__"}


def settings(path):
    """(key, value) for each setting line of a unit, comments left out."""
    with open(path) as f:
        for line in f:
            line = line.strip()
            if "=" in line and not line.startswith(("#", ";")):
                key, value = line.split("=", 1)
                yield key.strip(), value.strip()


def final(lines, key):
    """The values systemd ends with for a list setting: each assignment adds
    to the list, and an empty one clears it."""
    values = []
    for k, v in lines:
        if k == key:
            values = values + v.split() if v else []
    return values


def main():
    failed = total = 0
    for path in sorted(glob.glob("conf/*.service")):
        lines = list(settings(path))
        binds = [v for k, v in lines if k in ("BindPaths", "BindReadOnlyPaths")]
        late = [v for v in binds[1:]
                if all(PLACEHOLDER.fullmatch(w) and w not in ALWAYS_SET for w in v.split())]
        ok = not late
        print(f"{'PASS' if ok else 'FAIL'} {path}: a Bind line that can render empty comes first"
              + ("" if ok else f" (late: {', '.join(late)})"))
        failed += not ok
        total += 1

        if ("User", "__APP__") not in lines:
            continue
        ok = final(lines, "IPAddressAllow") == ["127.0.0.0/8"] and final(lines, "IPAddressDeny") == ["any"]
        print(f"{'PASS' if ok else 'FAIL'} {path}: the app's user is held to IPv4 loopback")
        failed += not ok
        total += 1
    if not total:
        print("FAIL no unit found in conf/")
        failed = 1
    print(f"{total - failed} of {total}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
