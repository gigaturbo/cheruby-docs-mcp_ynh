#!/usr/bin/env python3
"""Every line of a package's scripts that handles a secret runs with the
shell trace off. Run from the package root, as a tier-1 check:

    python3 -I tests/tools/trace.py SECRET [FILE...]

SECRET is a Python regex matching the lines that read, write or expand a
secret in that package, such as `--key=mcp_token|\\$token\\b`. FILE defaults
to every file in scripts/.

YunoHost runs the scripts with `set -x` and keeps the trace in
yunohost-cli.log, unredacted: a secret expanded while the trace is on lands
there. Each file is read line by line, following `set +o xtrace` and
`set -o xtrace`; a matching line outside such a block fails. A failure path
that turns the trace back on and dies (`set -o xtrace; ynh_die`) leaves the
next lines untraced. Some helpers end with `set -o xtrace` whatever the
state they found (RESTORERS, read from helpers 2.1): after a call to one,
the trace counts as on again.

Prints one line per file and exits 1 if any fails.
"""

import glob
import re
import sys

# Helpers 2.1 that turn the trace on before returning, directly or through
# one of these. ynh_app_setting_* restore the state they found, so they are
# not here.
RESTORERS = re.compile(r"\bynh_(config_add\w*|config_remove\w*|config_change_url_nginx|replace\w*"
                       r"|read_var_in_file|write_var_in_file|safe_rm|script_progression|setup_source"
                       r"|store_file_checksum|delete_file_checksum|backup_if_checksum_is_different"
                       r"|systemctl)\b")


def leaks(path, secret):
    off, found = False, []
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):
            code = "" if line.lstrip().startswith("#") else line.split(" #", 1)[0]
            if "set +o xtrace" in code:
                off = True
            elif "set -o xtrace" in code and not re.search(r"set -o xtrace;\s*ynh_die", code):
                off = False
            else:
                if secret.search(code) and not off:
                    found.append(n)
                if RESTORERS.search(code):
                    off = False
    return found


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    secret = re.compile(sys.argv[1])
    files = sys.argv[2:] or sorted(glob.glob("scripts/*"))
    failed = 0
    for path in files:
        lines = leaks(path, secret)
        print(f"{'FAIL' if lines else 'PASS'} {path}" + (f": a secret with the trace on, line {lines}" if lines else ""))
        failed += bool(lines)
    print(f"{len(files) - failed} of {len(files)}")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
