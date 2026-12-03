# SPDX-License-Identifier: MIT OR Apache-2.0
.PHONY: check
# What a change must pass before it is pushed; CI's `test` job calls the same script.
check:
	@tools/check.sh
