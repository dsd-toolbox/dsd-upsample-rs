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
name. From a build of your own, either give the shared file that name too:

```sh
ln -s libdsd_upsample.so target/release/libdsd_upsample.so.1
```

or link the static library:

```sh
cc -std=c11 -I crates/dsd-upsample-capi/include convert.c target/release/libdsd_upsample.a -lm -o convert
```

`-lm` was enough on Linux with glibc 2.44. The compiler names the full list of system libraries for the static
library as `-lc -lm -lrt -lpthread -lgcc_s -lutil -ldl`; add those that your system keeps apart from its C
library. `cargo rustc --release -p dsd-upsample-capi --crate-type staticlib -- --print native-static-libs`
prints the list for your system. The licence of the library is MIT OR Apache-2.0.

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

The three `NULL` arguments are the progress callback, the pointer that is passed to it, and the report: all
three are optional. Save it as `convert.c`. With a Linux release archive unpacked into the folder `dsd-upsample`, as
[Install](install.md#linux-archive) does:

```sh
cc -std=c11 -I dsd-upsample/include convert.c -L dsd-upsample/lib -ldsd_upsample -o convert
LD_LIBRARY_PATH=dsd-upsample/lib ./convert in.dsf out.dsf
```

A longer example, which lists the modulators and chooses one by name, is
[`examples/modulators.c`](../crates/dsd-upsample-capi/examples/modulators.c).

## Example: a stream

A player converts block by block. The library calls your output function with the DSD bytes of each push. This
program converts one second of silence from 44.1 kHz stereo PCM to DSD128:

```c
#include <stdio.h>
#include "dsd_upsample.h"

/* Called with the DSD bytes of each push: one buffer per channel, most significant bit first. */
static int32_t on_output(void *user, const uint8_t *const *channels, uint32_t n_channels, size_t bytes) {
    size_t *total = user;
    (void)channels;
    (void)n_channels;
    *total += bytes; /* a player sends channels[0] to channels[n_channels - 1] to its output here */
    return 0;        /* non-zero cancels the stream */
}

int main(void) {
    dsdup_settings s;
    dsdup_stream *stream;
    size_t total = 0;
    uint64_t delay, samples;
    static double block[441]; /* silence; PCM samples are doubles with full scale at +-1.0 */
    const double *chans[2] = {block, block};

    if (dsdup_settings_init(&s, DSDUP_OUT_DSD128) != DSDUP_OK) return 1;
    if (dsdup_stream_new(&s, DSDUP_IN_PCM, 44100, 2, on_output, &total, &stream) != DSDUP_OK) {
        fprintf(stderr, "%s\n", dsdup_last_error());
        return 1;
    }
    dsdup_stream_delay(stream, &delay);
    for (int i = 0; i < 100; i++) /* one second, 441 frames at a time */
        if (dsdup_stream_push_pcm(stream, chans, 441) != DSDUP_OK) return 1;
    if (dsdup_stream_finish(stream, &samples) != DSDUP_OK) return 1; /* the last bytes go to on_output */
    dsdup_stream_free(stream);
    printf("delay %llu samples; %llu samples per channel in %zu bytes\n",
           (unsigned long long)delay, (unsigned long long)samples, total);
    return 0;
}
```

Built against the static library as above, it prints
`delay 13869 samples; 5644800 samples per channel in 705600 bytes`.

The declarations, from the header:

```c
typedef int32_t (*dsdup_output_fn)(void *user, const uint8_t *const *channels,
                                   uint32_t n_channels, size_t bytes);

int32_t dsdup_stream_new(const dsdup_settings *settings, uint32_t input_kind,
                         uint32_t input_rate, uint32_t channels, dsdup_output_fn output,
                         void *user, dsdup_stream **stream);
int32_t dsdup_stream_push_dsd(dsdup_stream *stream, const uint8_t *const *channels, size_t bytes);
int32_t dsdup_stream_push_pcm(dsdup_stream *stream, const double *const *channels, size_t frames);
int32_t dsdup_stream_finish(dsdup_stream *stream, uint64_t *out_samples);
int32_t dsdup_stream_delay(const dsdup_stream *stream, uint64_t *delay);
void dsdup_stream_free(dsdup_stream *stream);
```

`input_kind` is `DSDUP_IN_PCM` or `DSDUP_IN_DSD`. `dsdup_stream_delay` gives the number of output samples that
the stream holds back, the delay of its filters (and 60 samples with `search4-n9`); `dsdup_stream_finish` delivers them to the output function.

## Functions

- **Settings:** one struct, `dsdup_settings`, filled with the defaults by `dsdup_settings_init` (order 6 at every rate;
  the command has other defaults at DSD64, DSD128 and DSD256). Its fields are
  the options of the command: output rate, order, gain, input limit, cutoff, filter (`DSDUP_FILTER_LINEAR`,
  `_MINIMUM`, `_APODIZING`, `_LONG`), modulator (`DSDUP_MODULATOR_CRFB`, `DSDUP_MODULATOR_SECOND_ORDER`,
  `DSDUP_MODULATOR_CRFB_DSD64_H144`, `DSDUP_MODULATOR_CRFB_DSD128_H144`, `DSDUP_MODULATOR_CRFB_DSD256_H140`,
  `DSDUP_MODULATOR_CRFB_DSD64_O8`, `DSDUP_MODULATOR_SEARCH4_N9`, or a name in `modulator_name`, which wins when it is not empty), dither,
  threads and no overwrite. There is no field for the command's `--bound` yet: the C interface always uses
  `clip`. `DSDUP_MODULATOR_CRFB_DSD64_H144` is for DSD64 output only, and input over full scale at 176.4 kHz and
  above can overload it: check `clipped` and `resets` in the counters of the report or of
  `dsdup_stream_counters` ([figures](quality.md#the-dsd64-modulator-crfb-dsd64-h144)).
  The same holds for `DSDUP_MODULATOR_CRFB_DSD128_H144`, for DSD128 output only
  ([figures](quality.md#the-dsd128-modulator-crfb-dsd128-h144)),
  for `DSDUP_MODULATOR_CRFB_DSD256_H140`, for DSD256 output only ([figures](quality.md#the-dsd256-modulator-crfb-dsd256-h140)),
  for `DSDUP_MODULATOR_CRFB_DSD64_O8`, for DSD64 output only
  ([figures](quality.md#the-dsd64-option-crfb-dsd64-o8)), and for `DSDUP_MODULATOR_SEARCH4_N9`, for DSD64 and DSD128
  output only ([figures](quality.md#the-search-modulator-search4-n9)).
- **A whole file:** `dsdup_convert_file`, with an optional progress callback that can cancel and an optional
  report. The output goes to a hidden temporary file next to it and is renamed on success. An error or a
  cancel leaves no partial file. An existing output is replaced by the complete new one, unless `no_overwrite`
  is set. The command sets it unless `--overwrite` is given (since 0.4.2). Set it too when your output names come
  from a user or a wildcard. A file that appears during the conversion is then kept as well
  (`DSDUP_ERR_EXISTS`). Only on a file system with neither hard links nor a rename that refuses to replace does a
  tiny window remain, between the last check and the rename.
- **Salvage mode:** `dsdup_convert_file_salvage` converts a damaged input up to its last good data. It fills an
  array of `dsdup_gap` and returns `DSDUP_DAMAGED` (10) when there are gaps. That is not an error: the output is
  written.
- **Room correction:** `dsdup_room_load` (from WAV or FLAC files) or `dsdup_room_from_taps`, then
  `dsdup_convert_file_room` or `dsdup_stream_new_room`. `dsdup_room_peak_gain_db` gives the filter's peak
  gain; `dsdup_room_free` frees it.
- **A stream:** `dsdup_stream_new`, then `dsdup_stream_push_dsd` or `dsdup_stream_push_pcm`, with the DSD
  output delivered to a callback, then `dsdup_stream_finish` and `dsdup_stream_free`. A stream gives the same
  bytes as a file conversion. Streams have no salvage mode.
- **Errors:** every function that returns `int32_t` returns a status code, except `dsdup_registry_count`, which
  returns a count, or -1 for an unknown kind. `dsdup_last_error()` gives the message of the last error.
- **Version and lists:** `dsdup_version()` returns the version string. `dsdup_registry_count` and
  `dsdup_registry_entry` list the filters (kind 0) and the modulators (kind 1) as name, a tab and a description.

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
  effect when the outer call returns. No callback follows, and the outer call returns `DSDUP_OK` but leaves its
  output parameters, such as `out_samples`, unwritten.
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
