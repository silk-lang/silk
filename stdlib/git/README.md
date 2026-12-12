# Read Git repositories

Use [`std.git.local`](local.vel) for read-only snapshots, [`std.git.objects`](objects.vel) for loose objects and [`std.git.remote`](remote.vel) for Git protocol v2. The common [object ID and reference parser](refs.vel) handles SHA-1 and SHA-256. No Git executable or native Git library is required.

## Current revision

Run this program in a working tree to print the full commit ID. It exits 2 for an unborn branch and 1 when repository metadata cannot be read.

```vel
import std.git.local { Repository }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  sys := SystemAllocator.new();
  a := AllocRef.from(&mut sys);
  repo := match Repository.open(a, ".") {
    .Ok(r) => r, .Err(_) => { return 1; },
  };
  refs := match repo.readRefs() {
    .Ok(snapshot) => snapshot, .Err(_) => { return 1; },
  };
  id := match refs.head().object {
    .Some(id) => id, .None => { return 2; },
  };
  hex: [64]u8 = {};
  n := match id.formatInto(hex[..]) {
    .Ok(n) => n, .Err(_) => { return 1; },
  };
  io.println(hex[..n]);
  return 0;
}
```

- Open an exact worktree root with `Repository.open(a, path)`. The `.git` entry may be a directory or a `gitdir: ` file. Use `Repository.openGitDir(a, path)` for a bare repository or its metadata directory. Relative paths remain relative, so keep the working directory stable.
- `readRefs()` owns a fresh snapshot. Keep its allocator alive. `entries()` starts with `HEAD` and continues in byte order. `find("refs/heads/main")` performs a binary search. All views borrow the snapshot. Reads do not lock the repository, so concurrent edits can produce an inconsistent snapshot or errors.
- `target()` gives the immediate symbolic target. A detached HEAD has no target. `object` follows up to five symbolic links. A missing target gives `None`, and a cycle or longer chain gives `SymbolicLoop`. Loose files override packed entries, including their peeled values. Only the packed file provides `peeled` tag IDs.
- For linked worktrees, `commondir` provides shared refs and objects. HEAD and the bisect, rewritten and worktree namespaces come from the worktree's own Git directory. The files backend is supported. Reftable returns `Unsupported`.
- The reader ignores lock files, invalid filenames and symlinks during traversal. Malformed contents at a valid reference path fail the snapshot to avoid returning a stale packed ID. The limits are 64 KiB per loose metadata file, 64 MiB for packed refs and 64 directory levels. Use trusted repository paths. Git metadata may point outside the working tree, and filesystem checks can race concurrent modifications.

## Inspect loose objects

`objects.readLoose(a, &repo, &id, scratch[..])` maps the compressed file from the common objects directory. `objects.decodeLoose(bytes, &id, scratch[..])` accepts compressed data from another source. Both check zlib framing, canonical type and size and the expected object ID. SHA-1 here serves Git compatibility and has known collision weaknesses.

Provide space for the inflated header and payload. `InflateFailed` covers broken streams and insufficient scratch space. Discard scratch on error. All successful views borrow scratch. Copy IDs before reusing the buffer.

- For a commit, call `objects.commit(obj)`. Read `tree`, `parentCount()`, `parent(index)`, raw `headers` and `message`. Author identities, encodings and signatures remain uninterpreted.
- For a tree, start a `usize` cursor at zero and call `objects.nextTree(obj, &mut cursor)` until `Ok(None)`. Each entry has a mode, raw name and object ID. The iterator does no checkout or path authorization.
- Blob and annotated tag payloads are available through `obj.data`. Packfiles and alternate object stores are outside the loose reader. `NotFound` can therefore occur for a valid commit in a packed repository.

## List remote references

Supply the transport and authentication. For a Git smart HTTP service, send the `Git-Protocol: version=2` header on both requests and check HTTP status and response types before decoding.

1. Fetch `info/refs?service=git-upload-pack` under the repository URL. Call `remote.capabilities(body)`. The parser also accepts the raw v2 advertisement of a stateless upload-pack service.
2. Call `remote.lsRefsRequest(a, caps, prefixes)`. Use an empty slice for all references. Servers can return extra names, so apply any required filtering locally. The request asks for symbolic targets, peeled IDs and unborn references where supported.
3. POST the resulting bytes to `git-upload-pack` with content type `application/x-git-upload-pack-request`. Pass the decoded response body to `remote.nextRef(body, caps, &mut offset)` starting at zero. Read through `Ok(None)` to verify the terminating flush. Names and targets borrow the response body.

The [packet module](pkt_line.vel) provides lower-level framing. The remote module handles discovery and listing only. It does not negotiate fetches, parse older protocol versions or follow redirects.
