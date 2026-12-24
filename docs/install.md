# Install

How to install the `dsd-upsample` command and the C library on Linux, macOS and Windows.

| System | Ways to install |
|---|---|
| Linux x86_64 and aarch64 | [`cargo install`](#with-cargo), or a [release archive](#linux-archive) (glibc 2.17 or later) |
| macOS 11 or later on Apple silicon, macOS 10.12 or later on Intel | [`cargo install`](#with-cargo), or the [release archive](#macos-archive) (universal, signed and notarised) |
| Windows 11, x64 | [`cargo install`](#with-cargo), or the [release zip](#windows-zip) (not code-signed yet) |

Windows on ARM is not supported. What is tested on which system is at the [end of this page](#what-is-tested).

## With cargo

With Rust 1.85 or later, on every system:

```sh
cargo install dsd-upsample-cli
```

<!-- TODO-RELEASE: 0.4.0. Until the release workflow has published the crates, crates.io holds 0.2.0, and this
command installs a version without --room, --modulator, --list-filters and --list-modulators. Remove this
comment when crates.io shows dsd-upsample-cli 0.4.0. -->

This builds the command and puts it in `.cargo/bin` in your home folder. With Rust from rustup that folder is
already on your `PATH`. With a distribution's Rust (for example Fedora's `cargo` package), run this line once
and open a new terminal. Paste it as it is: the shell reads `$HOME` and `$PATH` itself. It is for bash; for zsh,
write `~/.zshrc` in place of `~/.bashrc`.

```sh
echo 'export PATH="$HOME/.cargo/bin:$PATH"' >> ~/.bashrc
```

Then check:

```sh
dsd-upsample --version
```

It prints `dsd-upsample` and the version.

## Release archives

The [latest release](https://github.com/dsd-toolbox/dsd-upsample-rs/releases/latest) holds one archive per
system. Each archive has a file with its SHA-256 sum beside it (the same name with `.sha256` at the end) and a
build provenance attestation. The file names contain the version, so the commands below use `*` in its place.
They work when the folder holds one download of each kind.

Every archive unpacks into one folder with the command, the C library in `lib`, the header
`include/dsd_upsample.h`, the licences, `NOTICE` and `README.md`.

### Linux archive

Download two files from the latest release into an empty folder: the one whose name ends in
`-x86_64-unknown-linux-gnu.tar.gz` (or `-aarch64-unknown-linux-gnu.tar.gz`) and its `.sha256` file. Then, in
that folder:

```sh
sha256sum -c dsd-upsample-v*-x86_64-unknown-linux-gnu.tar.gz.sha256
mkdir dsd-upsample
tar -xzf dsd-upsample-v*-x86_64-unknown-linux-gnu.tar.gz --strip-components=1 -C dsd-upsample
dsd-upsample/dsd-upsample --version
```

The first command must print `OK` after the file name. For aarch64, write `aarch64` in place of `x86_64` in the
first and third line.

Put the command in a folder on your `PATH`, for example:

```sh
mkdir -p ~/.local/bin
cp dsd-upsample/dsd-upsample ~/.local/bin/
```

RHEL 9 and Ubuntu add `~/.local/bin` to the `PATH` of a regular user at login once the folder exists. Elsewhere,
add it yourself.

The archives need glibc 2.17 or later (RHEL 7 and later, Debian 8 and later). The release workflow refuses a
file that needs a newer one.

<!-- TODO-RELEASE: 0.4.0. Today the latest release is 0.3.0, whose Linux archives need glibc 2.34 (RHEL 9,
Debian 12, Ubuntu 22.04). The sentence above is true from 0.3.1 on. Remove this comment when the latest release
is 0.3.1 or later. -->

The aarch64 archive is built by a second workflow and is added to a release some time after the other files.
If the release can no longer take files, its notes link to a second release that holds the aarch64 files.

`lib` holds `libdsd_upsample.so.1` (with a `libdsd_upsample.so` link), `libdsd_upsample.a` and a pkg-config
file, `lib/pkgconfig/dsd_upsample.pc`, whose paths are relative to its own place.

### macOS archive

Download the file whose name ends in `-macos-universal.zip` and its `.sha256` file from the latest release. In
Terminal, in the folder with the two files:

```sh
shasum -a 256 -c dsd-upsample-v*-macos-universal.zip.sha256
ditto -x -k dsd-upsample-v*-macos-universal.zip .
dsd-upsample-v*-macos-universal/dsd-upsample --version
```

The first command must print `OK` after the file name. The archive holds one build for Apple silicon and Intel.
It is signed with a Developer ID and notarised by Apple.

Put the command in `/usr/local/bin`, which is on your `PATH` (macOS asks for your password):

```sh
sudo mkdir -p /usr/local/bin
sudo install -m 755 dsd-upsample-v*-macos-universal/dsd-upsample /usr/local/bin/
```

`lib` holds `libdsd_upsample.dylib`. Its install name is `@rpath/libdsd_upsample.dylib`, so add the folder you
keep it in to your program's run-time search path (`-Wl,-rpath,` followed by the folder). There is no
pkg-config file on macOS.

### Windows zip

Download the file whose name ends in `-x86_64-pc-windows-msvc.zip` and its `.sha256` file from the latest
release. The Windows files are not code-signed yet. Their names say `-unsigned` after the version
(`dsd-upsample-v0.3.0-unsigned-x86_64-pc-windows-msvc.zip` in release 0.3.0), and the SHA-256 sum is how you
check what you downloaded. The `*` in the commands below stands for that part of the name; PowerShell fills it
in. In PowerShell, in the folder with the two files:

```powershell
(Get-FileHash dsd-upsample-v*-x86_64-pc-windows-msvc.zip -Algorithm SHA256).Hash.ToLower() -eq (Get-Content dsd-upsample-v*-x86_64-pc-windows-msvc.zip.sha256).Split(' ')[0]
```

It must print `True`. If it does, unblock the zip (Windows marks every file that comes from the internet),
unpack it and run the command:

```powershell
Unblock-File dsd-upsample-v*-x86_64-pc-windows-msvc.zip
Expand-Archive dsd-upsample-v*-x86_64-pc-windows-msvc.zip -DestinationPath .
Get-Item dsd-upsample-v*-x86_64-pc-windows-msvc\dsd-upsample.exe | ForEach-Object { & $_.FullName --version }
```

To run `dsd-upsample` from any folder, copy it to a folder of its own and add that folder to your user `PATH`.
Run these lines once, as they are, and open a new PowerShell window:

```powershell
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\Programs\dsd-upsample"
Copy-Item dsd-upsample-v*-x86_64-pc-windows-msvc\dsd-upsample.exe "$env:LOCALAPPDATA\Programs\dsd-upsample"
[Environment]::SetEnvironmentVariable("Path", [Environment]::GetEnvironmentVariable("Path", "User") + ";$env:LOCALAPPDATA\Programs\dsd-upsample", "User")
```

`lib` holds `dsd_upsample.dll` with its import library `dsd_upsample.dll.lib`, and the static library
`dsd_upsample.lib`.

### Check where an archive was built

With the [GitHub CLI](https://cli.github.com/), signed in with `gh auth login`, this checks the attestation of
a downloaded archive. Give it the file name:

```sh
gh attestation verify dsd-upsample-v*-x86_64-unknown-linux-gnu.tar.gz --repo dsd-toolbox/dsd-upsample-rs
```

## As a library

- Rust: the crate [dsd-upsample](https://crates.io/crates/dsd-upsample) (Rust 1.83 or later). See
  [Library](library.md).
- C: `libdsd_upsample` and its header are in every release archive. See [C interface](c-api.md).

## What is tested

| System | Tests |
|---|---|
| Linux x86_64 | All tests with every change, on our own test machines. The release archive: all tests on the machine that builds it (GitHub, Ubuntu 24.04) |
| Linux aarch64 | Every night on GitHub (Ubuntu 24.04 on ARM). The release archive: all tests on the machine that builds it |
| macOS on Apple silicon | Every night on GitHub (macOS 15). The release archive: all tests on the machine that builds it (macOS 26) |
| macOS on Intel | Built, not run |
| Windows x64 | Every night on GitHub (Windows Server 2025). The release zip: all tests on the machine that builds it (Windows Server 2025) |

"All tests" includes the comparison of the output with stored hashes, so the output bytes are the same on these
systems. The published 0.3.0 files were also tested by hand on 24 December 2026 in virtual machines, on Windows 11 x64 and
macOS 27.2 on Apple silicon: checksum, version, and a conversion to DSD256 with the same bytes as on Linux. Whether a
later release had the same test is on its release page. No job tests Windows 11 or Windows 10 themselves, macOS versions older than 15, or Linux
distributions other than the ones named. The oldest systems in the first table are what the files are built
for.
