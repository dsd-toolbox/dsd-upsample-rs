#!/usr/bin/env python3
# SPDX-License-Identifier: MIT OR Apache-2.0
"""The full Miri list shards into five jobs, and the long tests do not share one.

Reads #[test] functions from the C interface crate. A test whose attribute
immediately above #[test] is #[cfg(not(miri))] is not part of the Miri list
(doc comments in between are ignored). Then runs miri-capi.sh in dry mode.
"""
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LIB = ROOT / "crates" / "dsd-upsample-capi" / "src" / "lib.rs"
SCRIPT = ROOT / ".github" / "scripts" / "miri-capi.sh"
N = 5
LONG = (
    "tests::no_callback_dsd128_finish",
    "tests::no_callback_dsd128_free",
    "tests::no_callback_pcm352_finish",
    "tests::no_callback_pcm352_free",
    "tests::queries_from_the_callback",
)


def miri_test_names(text: str) -> list[str]:
    lines = text.splitlines()
    names = []
    in_tests = False
    depth = 0
    for i, line in enumerate(lines):
        if not in_tests:
            if re.match(r"mod tests \{", line):
                in_tests = True
                depth = 1
            continue
        depth += line.count("{") - line.count("}")
        if depth <= 0:
            break
        if not re.match(r"\s*#\[test\]\s*$", line):
            continue
        j = i - 1
        while j >= 0 and (
            lines[j].strip() == "" or lines[j].strip().startswith("///") or lines[j].strip().startswith("//")
        ):
            j -= 1
        prev = lines[j].strip() if j >= 0 else ""
        if prev == "#[cfg(not(miri))]":
            continue
        k = i + 1
        while k < len(lines) and not re.search(r"\bfn\s+\w+", lines[k]):
            k += 1
        m = re.search(r"\bfn\s+(\w+)", lines[k])
        if not m:
            raise SystemExit(f"no function after #[test] at line {i + 1}")
        names.append(f"tests::{m.group(1)}")
    if not names:
        raise SystemExit("no Miri tests found")
    return names


def run_shard(list_file: Path, arg: str) -> list[str]:
    env = {
        "MIRI_DRY": "1",
        "MIRI_LIST_FILE": str(list_file),
        "PATH": "/usr/bin:/bin",
    }
    proc = subprocess.run(
        [str(SCRIPT), arg],
        cwd=ROOT,
        env=env,
        text=True,
        capture_output=True,
        check=False,
    )
    if proc.returncode != 0:
        sys.stderr.write(proc.stderr)
        sys.stderr.write(proc.stdout)
        raise SystemExit(f"miri-capi.sh {arg} exited {proc.returncode}")
    names = []
    for line in proc.stdout.splitlines():
        if line.startswith("miri-capi:"):
            continue
        if line.strip():
            names.append(line.strip())
    return names


def main() -> None:
    names = miri_test_names(LIB.read_text())
    missing = [n for n in LONG if n not in names]
    if missing:
        raise SystemExit(f"long tests missing from the Miri list: {missing}")
    with tempfile.NamedTemporaryFile("w", prefix="miri-list-", suffix=".txt", delete=False) as handle:
        handle.write("".join(f"{n}: test\n" for n in names))
        list_file = Path(handle.name)
    try:
        shards = [run_shard(list_file, f"capi:{k}/{N}") for k in range(1, N + 1)]
        flat = [n for shard in shards for n in shard]
        if sorted(flat) != sorted(names):
            raise SystemExit(f"shards are not the full list:\n  have {sorted(flat)}\n  want {sorted(names)}")
        if len(flat) != len(set(flat)):
            raise SystemExit(f"a test is in more than one shard: {flat}")
        owners = {n: i for i, shard in enumerate(shards, start=1) for n in shard}
        used = [owners[n] for n in LONG]
        if len(set(used)) != len(LONG):
            raise SystemExit(f"long tests share a shard: {list(zip(LONG, used))}")
        fast = run_shard(list_file, "fast")
        leaked = [n for n in fast if n in LONG]
        if leaked:
            raise SystemExit(f"fast mode still runs long tests: {leaked}")
        if sorted(fast + list(LONG)) != sorted(names):
            raise SystemExit(f"fast mode is not the list minus the long tests: {fast}")
    finally:
        list_file.unlink(missing_ok=True)


if __name__ == "__main__":
    main()
