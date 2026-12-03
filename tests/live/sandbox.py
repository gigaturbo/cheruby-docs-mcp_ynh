"""Check the installed app's sandbox (T-P-1), read-only. Run from the project
root on the server, with the dev venv and passwordless sudo:

    .venv/bin/python tests/live/sandbox.py

The token is read from docs.env into memory, never onto a command line.
Checks the tool server answers only with its token, that its units see only
their own folders, and that the app's user reaches on loopback only the
ports its nftables table opens. The indexer runs only now and then, so its
mounts are left to tests/check_units.py and T-M-5.

Prints one line per check and exits 1 if any fails.
"""

import os
import subprocess
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), os.pardir))
from check_server import call, tool  # noqa: E402

APP = "cheruby-docs-mcp"
ENV = f"/var/www/{APP}/docs.env"
HIDDEN = ["/var/www/nextcloud/config/config.php", "/var/lib/php/sessions",
          "/home/yunohost.app/nextcloud/data"]
OPEN_PORTS = [8771, 8774, 443, 4000]
# PostgreSQL, LDAP, Redis, the YunoHost API.
CLOSED_PORTS = [5432, 389, 6379, 6787]
CONNECT = "import socket,sys; socket.create_connection(('127.0.0.1', int(sys.argv[1])), 2)"


def sudo(*args):
    return subprocess.run(["sudo", "-n", *args], capture_output=True, text=True)


def env(key):
    return sudo("sed", "-n", f"s/^{key}=//p", ENV).stdout.strip()


def main_pid(unit):
    return subprocess.run(["systemctl", "show", "-p", "MainPID", "--value", unit],
                          capture_output=True, text=True).stdout.strip()


def inside(unit, *args):
    return sudo("nsenter", "-t", main_pid(unit), "-m", *args)


def connects(port, as_app):
    prefix = ["sudo", "-n", "setpriv", f"--reuid={APP}", f"--regid={APP}",
              "--clear-groups"] if as_app else []
    return subprocess.run([*prefix, "python3", "-I", "-c", CONNECT, str(port)],
                          capture_output=True).returncode == 0


def checks():
    token, port = env("DOCS_TOKEN"), int(env("DOCS_PORT"))
    yield "no token gets 401", call("tools/list", token="", port=port)[0] == 401
    yield "a wrong token gets 401", call("tools/list", token="x" * 40, port=port)[0] == 401
    yield "the token lists the tools", "search_documents" in call("tools/list", token=token, port=port)[1]
    yield "the token lists the folders", tool("list_folder", token=token, port=port)[0] == "ok"

    yield "the tool server is running", main_pid(APP) not in ("", "0")
    for path in HIDDEN:
        # `test ! -e`, so a failed nsenter does not read as a pass.
        yield f"the tool server cannot see {path}", inside(APP, "test", "!", "-e", path).returncode == 0
    yield "the tool server's /var/lib holds only its own folder", \
        inside(APP, "ls", "-A", "/var/lib").stdout.split() == [APP]
    for unit in (f"{APP}-embed", f"{APP}-rerank"):
        yield f"{unit} sees only bin and model", \
            inside(unit, "ls", "-A", f"/var/www/{APP}").stdout.split() == ["bin", "model"]

    for p in OPEN_PORTS:
        yield f"the app reaches port {p}", connects(p, as_app=True)
    for p in CLOSED_PORTS:
        # A port nothing listens on would pass for the wrong reason.
        yield f"the app is refused port {p}", connects(p, as_app=False) and not connects(p, as_app=True)


def main():
    results = list(checks())
    for name, ok in results:
        print(f"{'PASS' if ok else 'FAIL'} {name}")
    passed = sum(ok for _, ok in results)
    print(f"{passed} of {len(results)}")
    sys.exit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
