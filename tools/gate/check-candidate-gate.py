#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""check-candidate-gate: succeed only if the commit about to get a final release tag passed the
candidate gate (.forgejo/workflows/candidate-gate.yml).

    check-candidate-gate.py [SHA]        SHA defaults to HEAD of the checkout

The candidate-gate workflow's last job (`candidate-gate / verdict`) is green only if every gate item
passed, and then posts a commit status with that context on the commit it tested. This script
succeeds when (a verdict counts only if the gate account posted it):
  1. that exact commit has the status `candidate-gate / verdict` in state success; or
  2. the commit is a descendant of a release candidate commit that has it, and the changes since
     that candidate are only the ones docs/release-test-plan.md allows on top of the last candidate:
     the version and the date (version lines of Cargo.toml and Cargo.lock, CHANGELOG.md,
     CITATION.cff, docs/**; no source, tools or workflow file).
Needs the full history and tags (fetch-depth 0). Environment: FORGEJO_API (default
$GITHUB_SERVER_URL/api/v1), REPO (default $GITHUB_REPOSITORY), FORGEJO_TOKEN (read access; defaults
to GITHUB_TOKEN). Standard library only.
"""
import json
import os
import re
import subprocess
import sys
import urllib.request

CONTEXT = "candidate-gate / verdict"
# Only a status created by this account counts as a verdict (override: GATE_ACCOUNT).
GATE_ACCOUNT = "gate-verdict"
# What may differ between the last candidate and the final tag (release test plan, "Later candidates").
ALLOWED = [r"^CHANGELOG\.md$", r"^CITATION\.cff$", r"^docs/.*\.md$", r"^docs/quality/.*\.md$"]
VERSION_ONLY = ["Cargo.toml", "Cargo.lock", "crates/dsd-upsample/Cargo.toml",
                "crates/dsd-upsample-cli/Cargo.toml", "crates/dsd-upsample-capi/Cargo.toml"]


def git(*a):
    return subprocess.run(["git", *a], check=True, capture_output=True, text=True).stdout.strip()


def green(api, repo, token, sha):
    account = os.environ.get("GATE_ACCOUNT") or GATE_ACCOUNT
    rows = []
    for page in range(1, 21):  # all pages: a busy commit has many statuses
        req = urllib.request.Request(f"{api}/repos/{repo}/commits/{sha}/statuses?limit=50&page={page}",
                                     headers={"Authorization": f"token {token}"})
        got = json.load(urllib.request.urlopen(req))
        rows += got
        if len(got) < 50:
            break
    mine = [r for r in rows if r["context"] == CONTEXT
            and ((r.get("creator") or {}).get("login") or (r.get("creator") or {}).get("username")) == account]
    mine.sort(key=lambda r: r["created_at"], reverse=True)  # the newest one counts
    return bool(mine) and (mine[0].get("status") or mine[0].get("state")) == "success"


OWN_CRATES = {"dsd-upsample", "dsd-upsample-cli", "dsd-upsample-capi"}
VERSION_LINE = re.compile(r'^version = "[0-9][^"]*"\s*$')


def blank_release_versions(text, lock):
    """The text with the version lines of our own crates replaced by a marker: [package] and
    [workspace.package] in Cargo.toml, packages named in OWN_CRATES in Cargo.lock. A version in any
    other table (a table-form dependency, a foreign lock entry) stays and so counts as a change."""
    out, section, name = [], None, None
    for line in text.splitlines():
        t = line.strip()
        if t.startswith("["):
            section, name = t, None
        elif lock and section == "[[package]]" and name is None and t.startswith("name = "):
            name = t.split('"')[1] if '"' in t else None
        mine = (section == "[[package]]" and name in OWN_CRATES) if lock else \
            section in ("[package]", "[workspace.package]")
        out.append("version = <release>" if mine and VERSION_LINE.match(line) else line)
    return "\n".join(out)


def only_release_edits(rc, sha):
    for f in git("diff", "--name-only", "--no-renames", rc, sha).splitlines():
        if f in VERSION_ONLY:
            try:
                old, new = git("show", f"{rc}:{f}"), git("show", f"{sha}:{f}")
            except subprocess.CalledProcessError:
                return f"{f}: added or removed"
            lock = f.endswith(".lock")
            if blank_release_versions(old, lock) != blank_release_versions(new, lock):
                return f"{f}: changes other than the version of our own crates"
        elif not any(re.match(p, f) for p in ALLOWED):
            return f"{f}: not an edit the plan allows after the last candidate"
    return None


def main():
    sha = git("rev-parse", (sys.argv[1] if len(sys.argv) > 1 else "HEAD") + "^{commit}")
    api = os.environ.get("FORGEJO_API") or os.environ["GITHUB_SERVER_URL"] + "/api/v1"
    repo = os.environ.get("REPO") or os.environ["GITHUB_REPOSITORY"]
    token = os.environ.get("FORGEJO_TOKEN") or os.environ["GITHUB_TOKEN"]
    if green(api, repo, token, sha):
        print(f"check-candidate-gate: {sha[:12]} passed {CONTEXT}")
        return 0
    rcs = git("tag", "-l", "v*-rc*", "--merged", sha, "--sort=-v:refname").splitlines()
    why = []
    for t in rcs:
        rc = git("rev-list", "-n1", t)
        if not green(api, repo, token, rc):
            why.append(f"{t} ({rc[:12]}): no green {CONTEXT}")
            continue
        bad = only_release_edits(rc, sha)
        if bad is None:
            print(f"check-candidate-gate: {sha[:12]} = {t} ({rc[:12]}, gate green) plus release edits only")
            return 0
        why.append(f"{t} ({rc[:12]}): green, but {bad}")
        break  # the newest green candidate decides: anything else is a new candidate
    print(f"check-candidate-gate: REFUSED {sha[:12]}: no green {CONTEXT} for this commit or a "
          "candidate it differs from by release edits only", file=sys.stderr)
    for w in why:
        print("  " + w, file=sys.stderr)
    return 1


sys.exit(main())
