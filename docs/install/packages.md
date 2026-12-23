[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › [Install](README.md) › Packages

# Packages

Every package dsd-upsample ships as: the crates and the C library.

## Crates

| Crate | What |
|---|---|
| [dsd-upsample](https://crates.io/crates/dsd-upsample) | The Rust library ([API](https://docs.rs/dsd-upsample)) |
| [dsd-upsample-cli](https://crates.io/crates/dsd-upsample-cli) | The `dsd-upsample` command (`cargo install dsd-upsample-cli`) |
| `dsd-dsp` (in workspace; next release) | The DSP core split out of `dsd-upsample` (no I/O or file formats); configured for crates.io publishing in the release workflows |

The library needs Rust 1.83 or later; the command needs Rust 1.85 or later.

## C library

`libdsd_upsample` and its header are in every release archive: shared and static on Linux
x86_64, Linux aarch64 and Windows x64, shared on macOS. The Linux archives also hold a pkg-config file. See
[Linux](linux.md), [macOS](macos.md), [Windows](windows.md) and the
[C interface](../c-api.md).

## See also

- [Install](README.md)
- [C interface](../c-api.md)
- [Release process](../release.md)

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
