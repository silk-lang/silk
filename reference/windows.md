# Silk on Windows

The Windows target is `x86_64-pc-windows-msvc`. The compiler and runtime call Windows system
DLLs directly and require no C runtime. Native execution and self-hosting are tested on
Windows Server 2025 x64. A release carries its own LLVM at `lib\silk\llvm`; `SILK_CLANG` names
another `clang.exe` (LLVM 22 or newer, with LLD) instead.

## Install a published release

Once a release carries Windows assets, run this in PowerShell:

```powershell
irm https://raw.githubusercontent.com/silk-lang/silk/main/install.ps1 | iex
```

The installer uses `$env:SILK_HOME`, or `$env:USERPROFILE/.silk`. It installs `bin/silk.exe`
and a versioned compiler and standard library below `toolchains`. Add the home's `bin`
directory to your user `PATH`. Administrator privileges are unnecessary.

Set `SILK_RELEASE` to an exact tag such as `v1.2.3`, or use `SILK_CHANNEL=dev` for the latest
published development release. The default channel prefers a stable release and falls back
to development releases only before a stable release exists. `GITHUB_TOKEN` is optional and
is sent only to the GitHub API. `SILK_RELEASE_API` names a mirror of the releases API at
`https://api.github.com/repos/silk-lang/silk`; the installer then reads releases from the mirror,
sends it no token, and downloads only assets the mirror's own origin serves.

Before running downloaded code, the installer verifies the ZIP's SHA-256 against GitHub's
asset metadata. If `minisign` is installed, it also requires a valid release-key signature and
the exact trusted release comment. When GitHub supplies no digest, minisign verification is
required. The extracted compiler must report the selected version and carry a change snapshot identical to the published snapshot.

`silk use <version>` installs additional signed toolchains. `silk update self` updates the
tool and always checks the archive's minisign signature. On Windows, self-update retains
`.silk-previous.exe` beside the tool while the original image remains mapped. A later update
removes that retained link; if an older process still prevents removal, the current tool stays
unchanged. Publication is serialized with `.update.lock`.
The PowerShell installer uses the same tool backup and lock. Reinstalling a compiler version
retains its old directory at `toolchains/.silk-previous-toolchain` until the next installation,
so running compiler images are not removed during staging cleanup.

## mise

Use mise's GitHub backend with the Windows ZIP and its installed `bin` directory:

```toml
[tools."github:silk-lang/silk"]
version = "latest"
asset_pattern = "silk-{{ version }}-x86_64-pc-windows-msvc.zip"
strip_components = 1
bin_path = "bin"
```

Pin an explicit published Windows version for reproducible environments. mise verifies GitHub's
asset digest and keeps the compiler, tool, and standard library together. This configuration is
for Windows x86_64; do not reuse its asset pattern for Unix or ARM targets. Update the managed
installation through mise.

## Scoop

Each release generates `silk.json` from the exact Windows ZIP, including its SHA-256. Install
that manifest directly, substituting the release tag:

```powershell
scoop install https://github.com/silk-lang/silk/releases/download/v1.2.3/silk.json
```

A Scoop bucket maintainer can put the published manifest at `bucket/silk.json`. It contains
`checkver` and `autoupdate` entries for stable releases. A direct manifest URL does not register
an official bucket; use a newly published manifest to update such an installation. No bucket
repository is created by this feature. Both `silk.exe` and `silkc.exe` are exposed, and their
standard library stays beside them.

## Current filesystem scope

Native host tools accept explicit drive paths, such as `C:\work\project`. Internally the
machine namespace uses `/C:/work/project`; ordinary confined filesystem paths still use `/`.
Host paths preserve canonical WTF-8, including unpaired UTF-16 surrogates. Directory listings
preserve names and case; paths are not globally lowercased.

The native filesystem provider requires NTFS or ReFS. Relative symbolic links resolve
through retained directory handles, with `..` stopping at the provider root. Absolute symbolic
links and junctions must name that root or a descendant, with matching component spelling except
drive-letter case. Other absolute targets, differently spelled root aliases, and unknown reparse
tags report `Unsupported`. Resolution stops after 40 links with `InvalidPath`.

UNC roots use `/UNC/server/share/...` in the machine namespace and `\\server\share` as a
confined provider's native root. Reads, writes, exclusive creation, stat, directory creation, and
listing are supported. Remote atomic publication reports `Unsupported` before staging, and
deletion requires the server's POSIX disposition support. The tested Windows SMB redirector
rejected those rename/delete classes even though it reported NTFS or ReFS; the provider does not
substitute legacy operations with different sharing and retained-handle behavior.
Device roots, other filesystems (such as FAT32 or exFAT), and directory durability remain explicit
unsupported outcomes. Deleting or atomically replacing a final symlink or junction acts on the link itself.
Windows directories can be case sensitive, so blindly lowercasing names would merge distinct
files. Path bytes retain their case; host canonicalization obtains the final path from an open
handle. These restrictions are separate from the validated native compiler and release chain.

## Compiler cache writes

Windows writes semantic caches synchronously under a `LockFileEx` lock. A reader waits for an
earlier writer before reading. The detached-relaunch experiment had to reconstruct the live
semantic store, which took longer than assembling and writing the existing store's image.
Windows therefore uses the synchronous fallback; it does not launch a background cache process.
POSIX hosts retain their existing `fork` writer.
