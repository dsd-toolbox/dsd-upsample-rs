#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""Run one shard of `cargo test --workspace`, so the two slow integration tests run beside the rest instead of after it.

  tools/test-shard.py rest | mem_length-1 | mem_length-2 | stability     run that shard
  tools/test-shard.py --check                            print the split; exit 1 when a mem_length case is in no part or in two, or a heavy name no longer exists

Measured in CI (23 Dec 2026): mem_length 3 min, stability 1.5 min, everything else 1 min. A test target that appears later is in `rest`,
so nothing can be dropped by adding one (every target not listed as heavy runs in `rest`, by construction); a heavy name that no longer exists is an error. Environment as for cargo (CARGO_PROFILE_DEV_OPT_LEVEL etc.)."""
import json, os, subprocess, sys

HEAVY = {"mem_length": ("dsd-upsample", "mem_length"), "stability": ("dsd-upsample", "stability")}
# mem_length's seven cases are independent processes of one test binary (its heap counter is process-wide, so they cannot share a process):
# two jobs each run a part of them (MEM_LENGTH_CASES). Every case must be in exactly one part (--check), so none can be dropped.
MEM_PARTS = {
    "mem_length-1": ["pcm44k-stereo-to-dsd256", "pcm48k-stereo-to-dsd256", "pcm44k-stereo-to-dsd1024"],
    "mem_length-2": ["pcm192k-stereo-to-dsd256", "dsd64-stereo-to-dsd256", "pcm44k-5.1-to-dsd128", "pcm44k-stereo-to-dsd512"],
}
MEM_SRC = "crates/dsd-upsample/tests/mem_length.rs"


def mem_cases():
    import re
    return re.findall(r'^\s+name: "([^"]+)",', open(MEM_SRC).read(), re.M)


def mem_check():
    have, want = mem_cases(), [n for part in MEM_PARTS.values() for n in part]
    if sorted(have) != sorted(want):
        bad = sorted(n for n in {*have, *want} if have.count(n) != 1 or want.count(n) != 1)
        print(f"error: mem_length cases {bad} are not in exactly one part of MEM_PARTS")
        return 1
    return 0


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
        if mem_check():
            return 1
        for name in [*HEAVY, "rest"]:
            print(name, sorted(t for t in ts if shard_of(t) == name))
        return 0
    if len(argv) == 1 and argv[0] in MEM_PARTS:
        if mem_check():
            return 1
        os.environ["MEM_LENGTH_CASES"] = ",".join(MEM_PARTS[argv[0]])
        return run(["-p", "dsd-upsample", "--test", "mem_length"])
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
