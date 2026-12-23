#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Run one shard of `cargo test --workspace`, so the two slow integration tests run beside the rest instead of after it.

  tools/test-shard.py rest | mem_length | stability     run that shard
  tools/test-shard.py --check                            every test target is in exactly one shard (exit 1 otherwise)

Measured in CI (23 Dec 2026): mem_length 3 min, stability 1.5 min, everything else 1 min. A test target that appears later is in `rest`,
so nothing can be dropped by adding one; a heavy name that no longer exists is an error. Environment as for cargo (CARGO_PROFILE_DEV_OPT_LEVEL etc.)."""
import json, subprocess, sys

HEAVY = {"mem_length": ("dsd-upsample", "mem_length"), "stability": ("dsd-upsample", "stability")}


def targets():
    meta = json.loads(subprocess.check_output(["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"]))
    members = set(meta["workspace_members"])
    return [(p["name"], t["name"]) for p in meta["packages"] if p["id"] in members for t in p["targets"] if "test" in t["kind"]]


def shard_of(t):
    for name, key in HEAVY.items():
        if key == t:
            return name
    return "rest"


def run(args):
    print("+ cargo test --locked " + " ".join(args), flush=True)
    return subprocess.call(["cargo", "test", "--locked"] + args)


def main(argv):
    ts = targets()
    for key in HEAVY.values():
        if key not in ts:
            print(f"error: heavy test target {key} no longer exists: update HEAVY")
            return 1
    if argv == ["--check"]:
        for name in [*HEAVY, "rest"]:
            print(name, sorted(t for t in ts if shard_of(t) == name))
        return 0
    if len(argv) != 1 or argv[0] not in [*HEAVY, "rest"]:
        print(__doc__)
        return 2
    shard = argv[0]
    if shard in HEAVY:
        pkg, name = HEAVY[shard]
        return run(["-p", pkg, "--test", name])
    rc = run(["--workspace", "--lib", "--bins", "--examples"])
    rc = run(["--workspace", "--doc"]) or rc
    for pkg, name in ts:
        if shard_of((pkg, name)) == "rest":
            rc = run(["-p", pkg, "--test", name]) or rc
    return rc


sys.exit(main(sys.argv[1:]))
