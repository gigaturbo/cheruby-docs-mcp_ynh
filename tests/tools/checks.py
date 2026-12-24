#!/usr/bin/env python3
"""Run a project's checks, and say which ones its changes have made due.

    checks.py status
    checks.py run [NAME...] [--tier N]... [--stale] [--allow-disruptive]
    checks.py pass NAME "result line"
    checks.py ci NAME [--run ID]   record a tier-4 check from its run on GitHub
    checks.py why NAME             the covered files changed since its last pass
    checks.py carry NAME           keep a tier-4 pass after editing its table

Run from the repository root. The checks are declared in tests/checks.toml:

    [check.unit]
    tier = 1                       # 1 unit, 2 offline, 3 installed, 4 by hand
    run = "cd app && cargo test"   # through bash; absent for tier 4
    covers = ["app/src/**", "installed:/etc/systemd/system/app.service"]
    disruptive = false             # true: run only with --allow-disruptive
    id = "T-M-1"                   # the backlog id it took over, if any
    releases = true                # a release bump in manifest.toml counts too

A check is due ("stale") when its fingerprint differs from the one it last
passed against, and "failed" when its last run at the current fingerprint
failed, even after an earlier pass there: what broke may lie outside its files. The fingerprint hashes the check's own table, every covered
file and any file the `run` line names. Whole-line comments and blank lines are
left out of repository files, so a comment or wording edit makes nothing due.
The comment test is by line only: a line inside a string or a heredoc that
starts like a comment is left out too, so keep such text out of a check's
covered files or accept that editing it alone makes nothing due.
In a `manifest.toml`, a release bump makes nothing due: the top-level
`version` and the url and sha256 of a download from the package's own
releases are left out (see without_release), unless the check sets
`releases = true`: then the manifest is hashed whole.
An `installed:` entry hashes a file outside the repository as found on this
machine (`~` allowed), through `sudo -n` when it is not readable, so an
upgrade that rewrites it makes the check due even when the repository did
not move. Where the file may not be read and sudo is refused, as in a
sandbox, the check is "unknown": `run` and `pass` then refuse it, since the
result would be recorded against files nobody read.

With --stale, as the git hooks run it, `run` also fails while a tier-4
check with an `id` is stale and BACKLOG.md holds no open `### <id>` entry
above its `## Closed` section: the change that made it due must reopen it.
A check never passed in this clone does not count, since the record is per
clone.

`ci` reads the latest finished run, or the one named, of the one workflow
file the check covers, through `gh`. It records the result, at the commit the
run tested, only when no covered file differs between that commit and the
tree: a green run is a pass, a red one makes the check "failed". Comments and
release bumps are set aside as in the fingerprint, and so are the files git
ignores, which no run can hold.

Results go to .checks.json at the repository root, which stays out of git.
It keeps each check's last run and last pass: the fingerprint, the commit
(`+dirty` when the tree had changes), the date and the last line of output.

Exit status: 1 when a check run fails, 2 on a usage or manifest error, or a
result that cannot be recorded.
"""

import argparse
import datetime
import glob
import hashlib
import json
import os
import re
import shlex
import subprocess
import sys
import tomllib

MANIFEST = "tests/checks.toml"
LEDGER = ".checks.json"
TIERS = {1, 2, 3, 4}
# Whole-line comment markers by extension; files of other types are hashed raw.
COMMENT = {".rs": "//", ".js": "//", ".py": "#", ".sh": "#", ".toml": "#",
           ".service": "#", ".path": "#", ".conf": "#", "": "#"}
TAIL_ON_FAILURE = 30
RUNS_READ = 50
RUN_FIELDS = "databaseId,headSha,status,conclusion,updatedAt"
# How a run that tested something ends; a cancelled or skipped one did not.
RUN_OK = {"success": True, "failure": False, "timed_out": False}
UNREADABLE = "it covers an installed file that needs sudo, which is refused here"


def fail(message):
    print(f"checks: {message}", file=sys.stderr)
    sys.exit(2)


def load_manifest():
    try:
        with open(MANIFEST, "rb") as f:
            checks = tomllib.load(f).get("check", {})
    except FileNotFoundError:
        fail(f"no {MANIFEST} here; run from the repository root")
    for name, c in checks.items():
        if c.get("tier") not in TIERS:
            fail(f"{name}: tier must be one of 1, 2, 3, 4")
        if (c["tier"] == 4) != ("run" not in c):
            fail(f"{name}: a tier-4 check has no run line, and every other has one")
        if not c.get("covers"):
            fail(f"{name}: covers is empty, so nothing could ever make it due")
    return checks


def source_text(path, data=None):
    """A repository file with whole-line comments and blank lines left out.
    `data` is the file's content when read from elsewhere than the tree."""
    if data is None:
        with open(path, "rb") as f:
            data = f.read()
    marker = COMMENT.get(os.path.splitext(path)[1])
    if marker is None:
        return data
    keep = []
    for line in data.splitlines():
        s = line.strip()
        if not s or (s.startswith(marker.encode()) and not s.startswith((b"#[", b"#!"))):
            continue
        # The indentation stays: in Python and YAML it is code.
        keep.append(line.rstrip())
    if os.path.basename(path) == "manifest.toml":
        keep = without_release(keep)
    return b"\n".join(keep)


def without_release(lines):
    """A package manifest without what a release bump changes: the top-level
    `version`, and the url and sha256 of a download from the package's own
    releases (`<id>_ynh/releases/download/`). Those are built from repository
    files the checks cover already; any other download still counts."""
    own = next((re.search(rb'"([^"]+)"', l).group(1) for l in lines
                if re.match(rb'id\s*=\s*"', l)), None)
    keep, in_table, skip_sha = [], False, False
    for line in lines:
        s = line.strip()
        in_table = in_table or s.startswith(b"[")
        if not in_table and re.match(rb"version\s*=", s):
            continue
        if own and re.match(rb"[\w.]*url\s*=", s) and b"/" + own + b"_ynh/releases/download/" in s:
            skip_sha = True
            continue
        if skip_sha and re.match(rb"[\w.]*sha256\s*=", s):
            skip_sha = False
            continue
        keep.append(line)
    return keep


def installed_digest(pattern):
    """sha256sum of the deployed files, as root when they are not readable;
    None when they may not be read and sudo is refused.
    The shell expands the glob in $1 but never runs the pattern as code."""
    pattern = os.path.expanduser(pattern)
    denied = False
    for prefix in ([], ["sudo", "-n"]):
        # Exit 3 is sha256sum's failure; any other one is sudo's own.
        r = subprocess.run([*prefix, "sh", "-c", 'sha256sum -- $1 || exit 3', "sh", pattern],
                           capture_output=True, env={**os.environ, "LC_ALL": "C"})
        if r.returncode == 0:
            return r.stdout
        denied = denied or b"Permission denied" in r.stderr
    return None if denied and r.returncode != 3 else b"missing " + pattern.encode()


def repository_paths(check):
    """The repository files a check covers or its run line names, and the
    covers entries that match no file."""
    paths, missing = set(), []
    for entry in check["covers"]:
        if entry.startswith("installed:"):
            continue
        # Python's bytecode caches are not sources, though `conf/**` reaches them.
        matches = [p for p in glob.glob(entry, recursive=True)
                   if os.path.isfile(p) and "__pycache__" not in p.split(os.sep)]
        if not matches:
            missing.append(entry)
        paths.update(matches)
    for word in shlex.split(check.get("run", "")):
        # A link such as .venv/bin/python points outside the project.
        if os.path.isfile(word) and not os.path.islink(word):
            paths.add(os.path.normpath(word))
    return sorted(paths), missing


def fingerprint(check):
    """None when an installed file it covers cannot be read."""
    h = hashlib.sha256(json.dumps(check, sort_keys=True).encode())
    paths, missing = repository_paths(check)
    for entry in check["covers"]:
        if entry.startswith("installed:"):
            digest = installed_digest(entry.removeprefix("installed:"))
            if digest is None:
                return None
            h.update(digest)
        elif entry in missing:
            h.update(b"missing " + entry.encode())
    for p in paths:
        if check.get("releases") and os.path.basename(p) == "manifest.toml":
            with open(p, "rb") as f:
                h.update(p.encode() + b"\0" + f.read() + b"\0")
            continue
        h.update(p.encode() + b"\0" + source_text(p) + b"\0")
    return h.hexdigest()[:16]


def load_ledger():
    try:
        with open(LEDGER) as f:
            return json.load(f)
    except FileNotFoundError:
        return {}


def save_ledger(ledger):
    with open(LEDGER + ".tmp", "w") as f:
        json.dump(ledger, f, indent=1, sort_keys=True)
        f.write("\n")
    os.replace(LEDGER + ".tmp", LEDGER)


def commit():
    head = subprocess.run(["git", "rev-parse", "--short", "HEAD"],
                          capture_output=True, text=True).stdout.strip() or "none"
    dirty = subprocess.run(["git", "status", "--porcelain"],
                           capture_output=True, text=True).stdout.strip()
    return head + ("+dirty" if dirty else "")


def state(record, fp):
    if not record:
        return "never"
    if fp is None:
        return "unknown"
    last = record.get("run", {})
    if last.get("fingerprint") == fp and not last.get("ok"):
        return "failed"
    if record.get("pass", {}).get("fingerprint") == fp:
        return "fresh"
    return "stale"


def entry(fp, ok, result):
    return {"fingerprint": fp, "ok": ok, "result": result, "commit": commit(),
            "date": datetime.datetime.now().isoformat(timespec="seconds")}


def cmd_status(checks, ledger, _args):
    unknown = False
    for name, c in sorted(checks.items(), key=lambda kv: (kv[1]["tier"], kv[0])):
        record = ledger.get(name, {})
        last = record.get("pass")
        since = f"{last['commit']} {last['date'][:10]}" if last else "-"
        label = f"{name} ({c['id']})" if "id" in c else name
        now = state(record, fingerprint(c))
        unknown = unknown or now == "unknown"
        print(f"{c['tier']}  {now:7}  {label:28}  {since}")
    if unknown:
        print(f"unknown: {UNREADABLE}; run this where sudo works.")
    return 0


def run_one(name, check):
    print(f"== {name}", flush=True)
    r = subprocess.run(["bash", "-c", check["run"]], stdout=subprocess.PIPE,
                       stderr=subprocess.STDOUT, text=True)
    lines = [l for l in r.stdout.splitlines() if l.strip()]
    ok = r.returncode == 0
    if not ok:
        print("\n".join(lines[-TAIL_ON_FAILURE:]))
    result = lines[-1] if lines else f"exit {r.returncode}"
    print(f"{'PASS' if ok else 'FAIL'} {name}: {result}", flush=True)
    return ok, result


def cmd_run(checks, ledger, args):
    unknown = set(args.names) - set(checks)
    if unknown:
        fail(f"no check named {', '.join(sorted(unknown))}")
    failed = 0
    for name, c in sorted(checks.items(), key=lambda kv: (kv[1]["tier"], kv[0])):
        if args.names and name not in args.names:
            continue
        if args.tier and c["tier"] not in args.tier:
            continue
        if c["tier"] == 4:
            if args.names:
                print(f"-- {name}: by hand; record a pass with `checks.py pass`")
            continue
        fp = fingerprint(c)
        if args.stale and state(ledger.get(name), fp) == "fresh":
            continue
        if c.get("disruptive") and not args.allow_disruptive:
            print(f"-- {name}: disruptive, skipped without --allow-disruptive")
            continue
        if fp is None:
            print(f"-- {name}: not run, {UNREADABLE}")
            failed += 1
            continue
        ok, result = run_one(name, c)
        # Read again: another run may have recorded results meanwhile.
        ledger = load_ledger()
        record = ledger.setdefault(name, {})
        record["run"] = entry(fp, ok, result)
        if ok:
            record["pass"] = record["run"]
        failed += not ok
        save_ledger(ledger)
    if args.stale and os.path.isfile("BACKLOG.md"):
        with open("BACKLOG.md", encoding="utf-8") as f:
            open_part = f.read().split("\n## Closed", 1)[0]
        for name, c in sorted(checks.items()):
            if c["tier"] != 4 or "id" not in c or state(ledger.get(name), fingerprint(c)) != "stale":
                continue
            if not re.search(rf"^### {re.escape(c['id'])}\b", open_part, re.M):
                print(f"FAIL backlog: {name} is due again, but {c['id']} is not open in BACKLOG.md; "
                      f"reopen it, citing its last result (checks.py why {name})")
                failed += 1
    return 1 if failed else 0


def changed_since(commit, paths):
    """The paths whose text, as the fingerprint reads it, differs from that
    commit's; one absent there counts as changed."""
    changed = []
    for p in paths:
        r = subprocess.run(["git", "show", f"{commit}:{p}"], capture_output=True)
        if r.returncode != 0 or source_text(p, r.stdout) != source_text(p):
            changed.append(p)
    return changed


def cmd_why(checks, ledger, args):
    if args.name not in checks:
        fail(f"no check named {args.name}")
    last = ledger.get(args.name, {}).get("pass")
    if not last:
        print(f"{args.name}: never passed")
        return 0
    base = last["commit"].removesuffix("+dirty")
    paths, _ = repository_paths(checks[args.name])
    print(f"{args.name}: last pass on {last['commit']} {last['date'][:10]}: {last['result']}")
    changed = changed_since(base, paths)
    print("\n".join(changed) or f"No covered repository file differs from {base}: an `installed:` "
          "file, the check's own table, or an edit left uncommitted at that pass.")
    if last["commit"].endswith("+dirty"):
        print("That pass was on a tree with uncommitted changes, so the list may show more.")
    return 0


def cmd_carry(checks, ledger, args):
    """Keep a tier-4 pass across an edit of the check's table, such as a
    narrower covers, when no covered file changed since it, comments and
    release bumps aside as in the fingerprint."""
    if args.name not in checks:
        fail(f"no check named {args.name}")
    check, record = checks[args.name], ledger.get(args.name, {})
    last = record.get("pass")
    if check["tier"] != 4:
        fail(f"{args.name}: only a tier-4 pass is carried; run the check instead")
    if not last or last["commit"].endswith("+dirty"):
        fail(f"{args.name}: no pass on a clean commit to carry")
    if any(e.startswith("installed:") for e in check["covers"]):
        fail(f"{args.name}: covers a file outside the repository, which git cannot compare")
    paths, _ = repository_paths(check)
    if changed_since(last["commit"], paths):
        fail(f"{args.name}: a covered file changed since {last['commit']}; see `why`")
    record["run"] = record["pass"] = {**last, "fingerprint": fingerprint(check)}
    save_ledger(ledger)
    print(f"{args.name}: the pass of {last['commit']} {last['date'][:10]} carried")
    return 0


def cmd_pass(checks, ledger, args):
    if args.name not in checks:
        fail(f"no check named {args.name}")
    fp = fingerprint(checks[args.name])
    if fp is None:
        fail(f"{args.name}: not recorded, {UNREADABLE}")
    record = ledger.setdefault(args.name, {})
    record["run"] = record["pass"] = entry(fp, True, args.result)
    save_ledger(ledger)
    return 0


def workflow_runs(workflow):
    """That workflow's runs on GitHub, newest first. The repository is named
    from the remote: gh does not always work it out by itself."""
    remote = subprocess.run(["git", "remote", "get-url", "origin"],
                            capture_output=True, text=True).stdout.strip()
    try:
        r = subprocess.run(["gh", "run", "list", "-R", remote, "--workflow", workflow,
                            "--limit", str(RUNS_READ), "--json", RUN_FIELDS],
                           capture_output=True, text=True)
    except FileNotFoundError:
        fail("gh, GitHub's command, is not installed")
    if r.returncode != 0:
        fail(f"gh could not list the runs of {workflow}: {r.stderr.strip()}")
    return json.loads(r.stdout)


def differs_from(commit, check):
    """The covered files that are not in the tree as that commit holds them:
    changed, added or deleted since. Files git ignores are left out."""
    paths, _ = repository_paths(check)
    # -z: git otherwise quotes a name that is not plain ASCII.
    ignored = subprocess.run(["git", "check-ignore", "-z", "--stdin"], input="\0".join(paths),
                             capture_output=True, text=True).stdout.split("\0")
    deleted = subprocess.run(["git", "diff", "-z", "--name-only", "--no-renames", "--diff-filter=D",
                              commit, "--", *(f":(glob){e}" for e in check["covers"])],
                             capture_output=True, text=True, check=True).stdout.split("\0")
    return sorted({*changed_since(commit, [p for p in paths if p not in ignored]), *deleted} - {""})


def cmd_ci(checks, _ledger, args):
    if args.name not in checks:
        fail(f"no check named {args.name}")
    check = checks[args.name]
    workflows = [e for e in check["covers"] if e.startswith(".github/workflows/")]
    if check["tier"] != 4 or len(workflows) != 1:
        fail(f"{args.name}: only a tier-4 check that covers one workflow file has runs to read")
    if any(e.startswith("installed:") for e in check["covers"]):
        fail(f"{args.name}: covers a file outside the repository, which no run can test")
    runs = workflow_runs(os.path.basename(workflows[0]))
    if args.run:
        runs = [r for r in runs if r["databaseId"] == args.run]
    run = next((r for r in runs if r["conclusion"] in RUN_OK), None)
    if run is None:
        fail(f"{args.name}: no finished run {args.run or ''} among the last {RUNS_READ}")
    going = [str(r["databaseId"]) for r in runs[:runs.index(run)] if r["status"] != "completed"]
    if going:
        print(f"not finished yet, so not read: run {', '.join(going)}")
    sha, label = run["headSha"], f"run {run['databaseId']} at {run['headSha'][:7]}"
    if subprocess.run(["git", "cat-file", "-e", sha + "^{commit}"], capture_output=True).returncode:
        fail(f"{args.name}: not recorded, {label} tested a commit this clone does not have")
    differs = differs_from(sha, check)
    if differs:
        fail(f"{args.name}: not recorded, {label} ({run['conclusion']}) did not test these files "
             "as they are now:\n" + "\n".join(differs))
    ok = RUN_OK[run["conclusion"]]
    ended = datetime.datetime.fromisoformat(run["updatedAt"]).astimezone().replace(tzinfo=None)
    ledger = load_ledger()
    record = ledger.setdefault(args.name, {})
    record["run"] = {**entry(fingerprint(check), ok, f"{label}: {run['conclusion']}"),
                     "commit": sha[:7], "date": ended.isoformat(timespec="seconds")}
    if ok:
        record["pass"] = record["run"]
    save_ledger(ledger)
    print(f"{'PASS' if ok else 'FAIL'} {args.name}: {record['run']['result']}")
    return 0 if ok else 1


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("status").set_defaults(fn=cmd_status)
    r = sub.add_parser("run")
    r.add_argument("names", nargs="*")
    r.add_argument("--tier", type=int, action="append")
    r.add_argument("--stale", action="store_true")
    r.add_argument("--allow-disruptive", action="store_true")
    r.set_defaults(fn=cmd_run)
    s = sub.add_parser("pass")
    s.add_argument("name")
    s.add_argument("result")
    s.set_defaults(fn=cmd_pass)
    g = sub.add_parser("ci")
    g.add_argument("name")
    g.add_argument("--run", type=int, metavar="ID")
    g.set_defaults(fn=cmd_ci)
    w = sub.add_parser("why")
    w.add_argument("name")
    w.set_defaults(fn=cmd_why)
    c = sub.add_parser("carry")
    c.add_argument("name")
    c.set_defaults(fn=cmd_carry)
    args = p.parse_args()
    sys.exit(args.fn(load_manifest(), load_ledger(), args))


if __name__ == "__main__":
    main()
