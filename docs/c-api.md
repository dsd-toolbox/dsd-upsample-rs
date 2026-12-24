# C interface

What the C library `libdsd_upsample` offers. The full reference is the comments of its header,
[`dsd_upsample.h`](../crates/dsd-upsample-capi/include/dsd_upsample.h).

## Get the library

Every [release archive](install.md#release-archives) holds the library in `lib` and the header in `include`:
shared and static on Linux and Windows, shared on macOS. The Linux archives also hold a pkg-config file. To
build it yourself:

```sh
cargo build --release -p dsd-upsample-capi
```

On Linux this writes `libdsd_upsample.a` and `libdsd_upsample.so` to `target/release`. The shared file there
is not yet named `libdsd_upsample.so.1`, the name programs look for; the release archives have it under that
name. From a build of your own, link the static library:

```sh
cc -std=c11 -I crates/dsd-upsample-capi/include convert.c target/release/libdsd_upsample.a -lm -o convert
```

## Example

This program converts a file to DSD256 with the default settings:

```c
#include <stdio.h>
#include "dsd_upsample.h"

int main(int argc, char **argv) {
    if (argc < 3) return 2;
    dsdup_settings s;
    if (dsdup_settings_init(&s, DSDUP_OUT_DSD256) != DSDUP_OK) return 1;
    if (dsdup_convert_file(argv[1], argv[2], &s, NULL, NULL, NULL) != DSDUP_OK) {
        fprintf(stderr, "%s\n", dsdup_last_error());
        return 1;
    }
    return 0;
}
```

Save it as `convert.c`. With a Linux release archive unpacked into the folder `dsd-upsample`, as
[Install](install.md#linux-archive) does:

```sh
cc -std=c11 -I dsd-upsample/include convert.c -L dsd-upsample/lib -ldsd_upsample -o convert
LD_LIBRARY_PATH=dsd-upsample/lib ./convert in.dsf out.dsf
```

A longer example, which lists the modulators and chooses one by name, is
[`examples/modulators.c`](../crates/dsd-upsample-capi/examples/modulators.c).

## Functions

- **Settings:** one struct, `dsdup_settings`, filled with the defaults by `dsdup_settings_init`. Its fields are
  the options of the command: output rate, order, gain, input limit, cutoff, filter (`DSDUP_FILTER_LINEAR`,
  `_MINIMUM`, `_APODIZING`, `_LONG`), modulator (`DSDUP_MODULATOR_CRFB`, `DSDUP_MODULATOR_SECOND_ORDER`, or a
  name in `modulator_name`, which wins when it is not empty), dither, threads and no overwrite.
- **A whole file:** `dsdup_convert_file`, with an optional progress callback that can cancel and an optional
  report. The output goes to a hidden temporary file next to it and is renamed on success. An error or a
  cancel leaves no partial file.
- **Salvage mode:** `dsdup_convert_file_salvage` converts a damaged input up to its last good data. It fills an
  array of `dsdup_gap` and returns `DSDUP_DAMAGED` (10) when there are gaps. That is not an error: the output is
  written.
- **Room correction:** `dsdup_room_load` (from WAV or FLAC files) or `dsdup_room_from_taps`, then
  `dsdup_convert_file_room` or `dsdup_stream_new_room`. `dsdup_room_peak_gain_db` gives the filter's peak
  gain; `dsdup_room_free` frees it.
- **A stream:** `dsdup_stream_new`, then `dsdup_stream_push_dsd` or `dsdup_stream_push_pcm`, with the DSD
  output delivered to a callback, then `dsdup_stream_finish` and `dsdup_stream_free`. A stream gives the same
  bytes as a file conversion. Streams have no salvage mode.
- **Errors:** every function returns a status code. `dsdup_last_error()` gives the message of the last error.
- **Version and lists:** `dsdup_version()` returns the version string. `dsdup_registry_count` and
  `dsdup_registry_entry` list the filters (kind 0) and the modulators (kind 1) as name, a tab and a description.

<!-- TODO-RELEASE: 0.4.0. The temporary file has this name from 0.4.0 on; up to 0.3.1 it is NAME.partN.EXT.
Remove this comment when 0.4.0 is the latest release. -->

## Rules for streams

- PCM streams take 44.1, 88.2, 176.4 or 352.8 kHz, or 48, 96, 192 or 384 kHz. Other rates return
  `DSDUP_ERR_UNSUPPORTED`. DSD data is one buffer per channel, most significant bit first.
- Pointers to PCM samples, to filter taps and the `channels` arrays must be aligned for their type. A
  misaligned pointer is refused with `DSDUP_ERR_INVALID_ARGUMENT`.
- If the output callback returns non-zero, the call returns `DSDUP_ERR_CANCELLED`. That output is lost, and
  every later push or finish returns an error: free the stream.
- `dsdup_stream_finish` reports `input samples × output rate / input rate` output samples, rounded down. From
  48 kHz-family PCM that count need not be a multiple of 8: the last byte then carries the remaining samples in
  its high bits. `dsdup_stream_finish_exact` does the same for an input of exactly the given length, for DSD
  whose last byte is partly padding.
- A stream may be used from any thread, by one thread at a time. A call into a stream from its own callback
  returns `DSDUP_ERR_BUSY`, except `dsdup_stream_delay`. Freeing a stream from its callback is allowed; it takes
  effect when the outer call returns.
- A callback must return normally. A C++ exception or a `longjmp` must not leave it, because unwinding through
  the library ends the process.

## Compatibility

The ABI version is 1 (`DSDUP_ABI_VERSION`; on Linux the library is `libdsd_upsample.so.1`). Later versions with
this ABI only add functions, constants and fields at the end of `dsdup_settings` and `dsdup_report`.

- Every function that fills a struct takes the size of the caller's struct, so a newer library never writes
  past an older caller's struct. In C and C++ the macros `dsdup_settings_init`, `dsdup_convert_file`,
  `dsdup_convert_file_room` and `dsdup_convert_file_salvage` pass `sizeof` for you. Bindings in other
  languages call the functions with the ending `_sized` and pass the size of their own struct.
- The library zeroes the whole struct and then writes the fields it knows. Zero is the default of every field
  that was added later.
- Code that fills `dsdup_settings` by hand must zero it first (`memset`).
- The structs have no hidden padding: `dsdup_settings` is 88 bytes and `dsdup_report` 224 bytes on 32-bit and
  64-bit systems. The header checks this at compile time. The library still accepts the shorter
  `dsdup_settings` of earlier versions (48 and 56 bytes) and uses the defaults for the fields they lack.
- `dsdup_counters` never grows.

## Tests

`tools/c-smoke.sh` builds the library and runs a C test and the example against it, with AddressSanitizer and
UBSan when clang is installed. `tools/c-leak.sh` runs a leak loop under AddressSanitizer. Both run with every
change.
