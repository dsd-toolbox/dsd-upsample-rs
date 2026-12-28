[dsd-upsample-rs](../README.md) › [Documentation](README.md) › C interface

# C interface

What the C library offers and where its full reference lives: the header comments.

## Library and files

`crates/dsd-upsample-capi` builds `libdsd_upsample`: shared (soname `libdsd_upsample.so.1` on
Linux) and static, with the header `crates/dsd-upsample-capi/include/dsd_upsample.h`. The
release archives hold the library and the header; the Linux archives (x86_64 and aarch64) also hold a
pkg-config file (`lib/pkgconfig/dsd_upsample.pc`). On macOS and Windows, point the compiler
at `include/` and the linker at `lib/` yourself.

A build from source on Linux writes `target/release/libdsd_upsample.so`, but a program linked with it looks for
the soname, `libdsd_upsample.so.1`. Give it that name too, as the release archives do:

```sh
ln -s libdsd_upsample.so target/release/libdsd_upsample.so.1
```

## Functions

- One settings struct (`dsdup_settings`, initialised with `dsdup_settings_init`).
- Whole-file conversion (`dsdup_convert_file`) with a progress callback that can cancel and
  an optional report. The output is written to a hidden temporary `.dsd-upsample-XXXXXX.part` file next to it and
  renamed on success: an error or a cancel leaves no partial file, and an existing output
  is replaced only by a complete one. The library replaces an existing output unless `no_overwrite`
  is set (the command line, since 0.4.2, sets it unless `--overwrite` is given): a program that
  takes its output names from a user or from a wildcard should set it. With `no_overwrite`,
  the finished file is moved with a no-replace rename or hard link; on a file system that has
  none, an exclusive empty claim's identity is checked right before the rename (a tiny window
  remains).
- Salvage mode (`dsdup_convert_file_salvage`): like `dsdup_convert_file`, but an input that
  ends before its declared length is converted up to its last good data. It fills an array of
  `dsdup_gap` (position and length per channel, reason `DSDUP_GAP_TRUNCATED` or `DSDUP_GAP_CORRUPT`) and returns
  `DSDUP_DAMAGED` (10, not an error: the output is written) when there are gaps. It is a
  separate function so that the layouts of `dsdup_settings` and `dsdup_report` stay as they
  are. Streams have no salvage mode. See the [user guide](user-guide.md#damaged-input-salvage-mode).
- Room correction: `dsdup_room_load` (from WAV or FLAC impulse-response files) or
  `dsdup_room_from_taps`, `dsdup_room_peak_gain_db`, `dsdup_room_free`, `dsdup_convert_file_room`,
  and `dsdup_stream_new_room` (DSD output; 44.1, 88.2, 176.4 or 352.8 kHz; up to 6 channels and
  131072 taps).
- A streaming converter: `dsdup_stream_new`, push DSD (`dsdup_stream_push_dsd`) or PCM
  (`dsdup_stream_push_pcm`), receive DSD through an output callback, `dsdup_stream_finish`.
  PCM sample pointers and the `channels` arrays must be aligned for their type; a misaligned one is
  refused with `DSDUP_ERR_INVALID_ARGUMENT`.
  If the output callback returns non-zero, the call returns `DSDUP_ERR_CANCELLED`; that output
  is lost and the stream is poisoned (every later push or finish returns an error, so free it).
  PCM streams take 44.1, 88.2, 176.4 or 352.8 kHz, or 48, 96, 192 or 384 kHz (resampled
  by 147/160 first; `dsdup_stream_delay` includes the resampler's delay, 182 samples at
  the 44.1 kHz-family rate); other rates return `DSDUP_ERR_UNSUPPORTED`.
  `dsdup_stream_finish` reports `input samples × output rate / input rate`, rounded down.
  For 48 kHz-family PCM (48,001 frames at 48 kHz, for example) that count need not be a
  multiple of 8: the last byte then carries the remaining samples in its high bits and
  idle-pattern bits below them. 44.1 kHz-family PCM always gives whole bytes.
  `dsdup_stream_finish_exact` does the same for an input of exactly the given number of
  samples per channel, for DSD whose last byte is partly padding; `dsdup_stream_free` frees a
  stream (NULL is ignored).
- Status codes, with a message from `dsdup_last_error()`.
- `dsdup_version()` returns the library's version string (static; never free it).
- `dsdup_registry_count(kind)` and `dsdup_registry_entry(kind, index, buf, cap)` list the registered filters (`kind` 0) and modulators (`kind` 1) as `name<TAB>description`; a new entry in the library shows up without a change in the caller.

## Ownership and threading

The header documents ownership, threading and reentrancy: a call into a stream from its own
callback returns `DSDUP_ERR_BUSY` (including `dsdup_stream_counters`; read the counters after
the call returns), except `dsdup_stream_delay`, which works there, and freeing a stream from its callback is deferred to the
end of the outer call, which returns `DSDUP_OK` without calling the callback again, so the
callback may free its user data with the stream. Callbacks must return normally: a C++
exception or a `longjmp` must not leave a callback, because unwinding through the library
aborts the process.

## ABI evolution

ABI version 1 (`DSDUP_ABI_VERSION`, soname `libdsd_upsample.so.1`) stays compatible across
1.x releases: they only add functions, constants and fields at the end of `dsdup_settings`
and `dsdup_report`. So that a newer library never writes past an older caller's struct, every
function that fills a struct takes the caller's size:

- `dsdup_settings_init(s, output)` is a macro for
  `dsdup_settings_init_sized(s, sizeof(dsdup_settings), output)`;
- `dsdup_convert_file(..., report)` is a macro for
  `dsdup_convert_file_sized(..., report, sizeof(dsdup_report))`.
- `dsdup_convert_file_room(...)` is a macro for `dsdup_convert_file_room_sized(...)`, passing
  `sizeof(dsdup_report)` after `report`.
- `dsdup_convert_file_salvage(...)` is a macro for `dsdup_convert_file_salvage_sized(...)`,
  which takes `sizeof(dsdup_report)` after `report` in the same way.

The library writes exactly the caller's size: it zeros all of it, then writes the fields it
knows, so fields of a newer header that it does not know read 0 (the default of every field
added later). A struct
smaller than ABI 1.0's (48 bytes for `dsdup_settings`) is refused with `DSDUP_ERR_INVALID_ARGUMENT` before anything is
written or converted. When reading `dsdup_settings`, the library takes the size from
`struct_size` (set by `dsdup_settings_init`) and uses the defaults for fields the caller's
struct lacks. `dsdup_counters` never grows.

The structs have no implicit padding on 64-bit or 32-bit targets: every byte belongs to a
field, so every byte the library fills is defined, and a field added later always changes
`sizeof` (a field placed in padding would not, and `struct_size` could not tell the versions
apart). `dsdup_settings` (88 bytes; 48 bytes up to and including `band` in the first release, and 56 bytes up to and including `modulator`, which the
library still accepts: the fields after them read as their defaults) has `uint32_t band` (the modulator's noise-shaping band:
0 = `DSDUP_BAND_AUDIO`, the default that `dsdup_settings_init` writes and the only band of
this release; 1 is reserved for a later release; every value but 0 is refused with
`DSDUP_ERR_INVALID_ARGUMENT`), then `uint32_t filter` (the audio-band filter, `DSDUP_FILTER_LINEAR` 0 by default, `DSDUP_FILTER_MINIMUM` 1, `DSDUP_FILTER_APODIZING` 2, `DSDUP_FILTER_LONG` 3: see the [user guide](user-guide.md#filter-presets); a preset needs DSD output and no cutoff) and `uint32_t modulator` (`DSDUP_MODULATOR_CRFB` 0 by default, `DSDUP_MODULATOR_SECOND_ORDER` 1, `DSDUP_MODULATOR_CRFB_DSD64_H144` 2: the index in the modulator registry; `second-order` needs DSD output and ignores `order`; `crfb-dsd64-h144` needs DSD64 output and ignores `order`), then `char modulator_name[32]` (the modulator by registry name, NUL-terminated, at most 31 characters, for example `second-order`; empty by default, which uses `modulator`; a non-empty name wins over `modulator`; an unknown name, or one without a NUL in its 32 bytes, is refused with `DSDUP_ERR_INVALID_ARGUMENT` and `dsdup_last_error` says why; the names are the ones `dsdup_registry_entry(1, ...)` lists, and the output equals the library call with the same name; a byte array, not a pointer, so the layout is the same on every target; example: `crates/dsd-upsample-capi/examples/modulators.c`), and `dsdup_report`
(224 bytes) has `uint32_t reserved` after `channels`. Code that fills `dsdup_settings` by
hand must zero it (`memset`) first, which selects the defaults of fields it does not know. The library always writes 0 to the
report's `reserved`. The Rust side checks the sizes and offsets at compile time, and the
header does too with `_Static_assert` (C11) or `static_assert` (C++11).

`dsdup_settings` has no input bound setting yet, so callers selecting
`DSDUP_MODULATOR_CRFB_DSD64_H144` always get the default `clip` bound. Input over full scale at
176.4 kHz and above can overload this modulator; `dsdup_report.counters` and
`dsdup_stream_counters` report the resulting `clipped` and `resets` counts.

C and C++ code calls the macros and needs only to
be compiled against the header; bindings in other languages call the `_sized` functions with
the size of their own struct.

## Testing

`tools/c-smoke.sh` builds the library and runs a C test and the
`crates/dsd-upsample-capi/examples/modulators.c` example against it (with AddressSanitizer and
UBSan when clang is installed). `tools/c-leak.sh` runs a leak loop under AddressSanitizer
([results](measurements.md#long-running-use-threads-and-memory)).

## See also

- [Options](options.md): the same settings on the command line
- [Design](design.md)
- [Install: packages](install/packages.md)
- [Rust API](https://docs.rs/dsd-upsample) on docs.rs

Part of the [DSD Toolbox](https://github.com/dsd-toolbox/dsd-toolbox).
