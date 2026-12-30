#!/bin/sh
# SPDX-License-Identifier: MIT OR Apache-2.0
# Release test plan item 7: measure the previous and the new build with the pinned audioproof
# suite (suites/upconverter.toml) and write docs/quality/VERSION.md.
#
#   tools/quality-compare.sh OLD-CLI NEW-CLI VERSION
#   tools/quality-compare.sh --dry-run [--profile quick] OLD-CLI NEW-CLI VERSION
#   tools/quality-compare.sh --repeat 3 CLI
#
# Exit status: 0 no regression, 1 a regression beyond repeatability, 2 the run failed.
# Needs audioproof at the commit the suite pins, as `audioproof` on PATH or named by AUDIOPROOF
# (tools/quality/build-audioproof.sh builds it), and Python 3.11 with its standard library.
# Method: docs/quality.md. Options: python3 tools/quality/compare.py --help.
set -eu
command -v "${AUDIOPROOF:-audioproof}" >/dev/null || { echo "quality-compare: audioproof is not on PATH" >&2; exit 2; }
exec python3 "$(dirname "$0")/quality/compare.py" "$@"
