"""Check the installed app's MCP token (T-P-3). Run from the project root on
the server, with the dev venv and passwordless sudo:

    .venv/bin/python tests/live/mcp_token.py            read-only
    .venv/bin/python tests/live/mcp_token.py --rotate   makes a new token

Read-only: `cheruby-docs-mcp token` prints the address and the token
docs.env holds, and the token is in no YunoHost log. --rotate presses the
panel's New token through `token --new`: the old token gets 401, the new one
answers, and neither is in a log. It logs out every MCP client using the
token, which then needs the new one.

Tokens go to a mode-600 file for grep, never onto a command line: sudo logs
its arguments. The folder scope a token opens is checked offline by
tests/check_server.py.

Prints one line per check and exits 1 if any fails.
"""

import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir))
from check_server import call  # noqa: E402

APP = "cheruby-docs-mcp"
ENV = f"/var/www/{APP}/docs.env"
LOGS = "/var/log/yunohost"


def sudo(*args):
    return subprocess.run(["sudo", "-n", *args], capture_output=True, text=True)


def env(key):
    return sudo("sed", "-n", f"s/^{key}=//p", ENV).stdout.strip()


def in_no_log(*tokens):
    """No log holds a token, rotated ones included. grep and zgrep exit 1
    when nothing matched; 0 is a match and 2 an error, both a failure."""
    with tempfile.NamedTemporaryFile("w", prefix="token-") as f:
        f.write("\n".join(tokens) + "\n")
        f.flush()
        plain = sudo("grep", "-rlFf", f.name, LOGS).returncode == 1
        rotated = sudo("find", LOGS, "-name", "*.gz").stdout.split()
        return plain and (not rotated or sudo("zgrep", "-lFf", f.name, *rotated).returncode == 1)


def checks(rotate):
    token, port = env("DOCS_TOKEN"), env("DOCS_PORT")
    lines = sudo(APP, "token").stdout.splitlines()
    yield "`token` prints the address", lines[:1] == [f"Address: http://127.0.0.1:{port}/mcp"]
    yield "`token` prints the token docs.env holds", len(lines) > 1 and lines[1].split()[-1:] == [token]
    yield "the token is in no YunoHost log", in_no_log(token)
    if not rotate:
        return
    yield "`token --new` succeeds", sudo(APP, "token", "--new").returncode == 0
    new = env("DOCS_TOKEN")
    yield "the token changed", bool(new) and new != token
    yield "the old token gets 401", call("tools/list", token=token, port=int(port))[0] == 401
    yield "the new token answers", call("tools/list", token=new, port=int(port))[0] == 200
    yield "neither token is in a YunoHost log", in_no_log(token, new)


def main():
    rotate = sys.argv[1:] == ["--rotate"]
    results = list(checks(rotate))
    for name, ok in results:
        print(f"{'PASS' if ok else 'FAIL'} {name}")
    if rotate:
        print("Every MCP client using this server needs the new token: sudo cheruby-docs-mcp token")
    passed = sum(ok for _, ok in results)
    print(f"{passed} of {len(results)}")
    sys.exit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
