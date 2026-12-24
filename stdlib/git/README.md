# Read Git repositories

Use [`std.git.local`](local.silk) for read-only snapshots, [`std.git.objects`](objects.silk) for loose objects and payloads, [`std.git.pack`](pack.silk) for indexed and unindexed packs, and [`std.git.remote`](remote.silk) for Git protocol v2. The common [object ID and reference parser](refs.silk) handles SHA-1 and SHA-256. No Git executable or native Git library is required.

## Current revision

Run this program in a working tree to print the full commit ID. It exits 2 for an unborn branch and 1 when repository metadata cannot be read.

```silk
import std.git.local { Repository }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = AllocRef.from(&mut sys)
  var repo = match Repository.open(a, ".") {
    .Ok(r) => r, .Err(_) => { return 1 },
  }
  var refs = match repo.readRefs() {
    .Ok(snapshot) => snapshot, .Err(_) => { return 1 },
  }
  var id = match refs.head().object {
    .Some(id) => id, .None => { return 2 },
  }
  var hex: [64]u8 = {}
  var n = match id.formatInto(hex[..]) {
    .Ok(n) => n, .Err(_) => { return 1 },
  }
  io.println(hex[..n])
  return 0
}
```

- Open an exact worktree root with `Repository.open(a, path)`. The `.git` entry may be a directory or a `gitdir: ` file. Use `Repository.openGitDir(a, path)` for a bare repository or its metadata directory. Relative paths remain relative, so keep the working directory stable.
- `readRefs()` owns a fresh snapshot. Keep its allocator alive. `entries()` starts with `HEAD` and continues in byte order. `find("refs/heads/main")` performs a binary search. All views borrow the snapshot. Reads do not lock the repository, so concurrent edits can produce an inconsistent snapshot or errors.
- `target()` gives the immediate symbolic target. A detached HEAD has no target. `object` follows up to five symbolic links. A missing target gives `None`, and a cycle or longer chain gives `SymbolicLoop`. Loose files override packed entries, including their peeled values. Only the packed file provides `peeled` tag IDs.
- Use `refs.namespace(name)` to classify a branch, tag, remote-tracking branch or other ref. `refs.shortName(name)` produces display text. Keep the full name for lookups. `refs.matches(name, prefixes)` filters local or remote names by byte prefix. An empty list selects everything. Compare object IDs with `id.eq(&other)`.
- For linked worktrees, `commondir` provides shared refs and objects. HEAD and the bisect, rewritten and worktree namespaces come from the worktree's own Git directory. The files backend is supported. Reftable returns `Unsupported`.
- The reader ignores lock files, invalid filenames and symlinks during traversal. Malformed contents at a valid reference path fail the snapshot to avoid returning a stale packed ID. The limits are 64 KiB per loose metadata file, 64 MiB for packed refs and 64 directory levels. Use trusted repository paths. Git metadata may point outside the working tree, and filesystem checks can race concurrent modifications.

## Inspect loose objects

`objects.readLoose(a, &repo, &id, scratch[..])` maps the compressed file from the common objects directory. `objects.decodeLoose(bytes, &id, scratch[..])` accepts compressed data from another source. Both check zlib framing, canonical type and size and the expected object ID. SHA-1 here serves Git compatibility and has known collision weaknesses.

Provide space for the inflated header and payload. `InflateFailed` covers broken streams and insufficient scratch space. Discard scratch on error. All successful views borrow scratch. Copy IDs before reusing the buffer.

- For a commit, call `objects.commit(obj)`. Read `tree`, `parentCount()`, `parent(index)`, raw `headers` and `message`. Author identities, encodings and signatures remain uninterpreted.
- For a tree, start a `usize` cursor at zero and call `objects.nextTree(obj, &mut cursor)` until `Ok(None)`. Each entry has a mode, raw name and object ID. The iterator does no checkout or path authorization.
- For a single raw entry name, use `objects.findTree(obj, name)`. This checks all records and rejects duplicate matches. Use `objects.tag(obj)` for an annotated tag’s target ID, declared kind, name, headers and raw message. Tag signatures are preserved without verification.
- Read a blob through `obj.data`. Packfiles and alternate object stores are outside the loose reader. `NotFound` can therefore occur for a valid commit in a packed repository.

## Read packed objects

```silk
import std.git.pack as pack { ObjectId, Limits, PackError }
import std.git.local { Repository }
import std.git.objects { Object }
import std.mem.allocator { AllocRef }

fn lookup<'a>(a: AllocRef, repo: &Repository, id: &ObjectId, output: &'a mut [u8],
              temp: &mut [u8], delta: &mut [u8]) -> Result<Object<'a>, PackError> {
  return pack.read(a, repo, id, Limits.defaults(), output, temp, delta)
}
```

- This helper tries loose objects first, then searches matching `objects/pack/pack-*.idx` files in the shared Git directory. It validates a matching index and pack before returning the object. A missing ID in the index is a lookup miss. This lookup does not audit unrelated packs or search alternate object stores.
- For a shared clone, use `pack.readWithAlternates(a, &repo, paths, &id, limits, output, temp, delta)`. Supply a slice of trusted objects directories in search order. Only a missing object permits fallback. No paths are taken automatically from `objects/info/alternates` or the environment. Use `pack.readFrom` or `objects.readLooseFrom` with one explicit objects directory in place of a repository.
- Use separate, nonoverlapping buffers. Size both `output` and `temp` to hold the largest reconstructed object in a chain. Leave room for the canonical header for loose objects. Size `delta` for the largest inflated delta program. Discard all three buffers on error. A returned object borrows only `output`. `Object.fromPayload(kind, data, format)` creates a view over raw object bytes. Call `obj.id()` to compute its canonical object ID.
- For repeated reads keep `var p = try Pack.open(a, packBytes, indexBytes, format, limits)` alive. The reader borrows the pack bytes and owns its lookup tables. Opening checks pack v2 or v3, index v1 or v2, checksums, fanout, sorted names, offsets and entry headers. For index v2, it checks CRCs and supports 64-bit offsets. Use `p.objectAt(i)` from zero to `p.count()` in index order. `p.offset(&id)` finds the offset. `p.read(&id, output, temp, delta)` validates zlib streams, resolves OFS_DELTA and REF_DELTA entries and checks the object ID at each step. `p.verifyAll(output, temp, delta)` checks all chains.
- `p.peel(&id, output, temp, delta)` follows up to 128 annotated tags and checks the declared target types. `p.lookup(&id, "src/main.silk", output, temp, delta)` starts at a tag, commit or tree, then returns the final entry's mode and ID. It rejects empty, absolute and dot component paths. It never follows symlinks or crosses into submodules. Only intermediate objects need to be present. Read the leaf separately with `p.read(&entry.object, output, temp, delta)`.
- For an incoming self-contained PACK, call `Pack.scan(a, packBytes, format, limits, output, temp, delta)` to construct lookup tables without a preexisting index. This also handles forward references. `p.encodeIndex(a)` returns a complete v2 index. The module never installs a pack, updates a ref or extracts a tree. Thin packs need external bases and are unsupported.
- Select `ObjectFormat.Sha1` or `ObjectFormat.Sha256`. The default limit is 1,048,576 entries. Delta depth is capped at 128. The default 1 GiB work budget charges each inflated byte and every reconstructed delta output, including repeated work on shared bases. It applies per call to `read`, `scan`, `peel`, `lookup` or `verifyAll`. Set separate input-size limits for pack and index bytes. Hashing a supplied file reads the entire file. The tables consume memory proportional to the entry count. Trust the source of expected IDs independently of the pack checksums.

## List remote references

Use [the smart HTTP client](smart_http.silk) below or provide another transport. For a Git smart HTTP service, send the `Git-Protocol: version=2` header on both requests and check HTTP status and response types before decoding.

1. Fetch `info/refs?service=git-upload-pack` under the repository URL. Call `remote.capabilities(body)`. The parser also accepts the raw v2 advertisement of a stateless upload-pack service.
2. Call `remote.lsRefsRequest(a, caps, prefixes)`. Use an empty slice for all references. Servers can return extra names, so apply `refs.matches(name, prefixes)` locally. The request asks for symbolic targets, peeled IDs and unborn references where supported.
3. POST the resulting bytes to `git-upload-pack` with content type `application/x-git-upload-pack-request`. Pass the decoded response body to `remote.nextRef(body, caps, &mut offset)` starting at zero. Read through `Ok(None)` to verify the terminating flush. Names and targets borrow the response body.

The [packet module](pkt_line.silk) provides lower-level framing. Use [std.git.fetch](fetch.silk) to encode requests and decode replies independently of HTTP.

For older servers choose `service.listLegacy(&mut client, protocol)` explicitly. Use `Protocol.V0` or `Protocol.V1` with [`legacy.Refs.advertisement(response.body())`](legacy.silk). For a static repository use `Protocol.Dumb` with `legacy.Refs.dumb(response.body())`. Keep the response alive and call `next()` through `Ok(None)`. The iterator pairs annotated tags with their peeled IDs and reports advertised symbolic HEAD targets. Static listings usually omit HEAD. The client never downgrades after a v2 error.

## Fetch a pack over HTTPS

The following read-only example fetches one commit at the remote HEAD. Link the libcrypto of OpenSSL 3 with `-lcrypto` for HTTPS. A plain HTTP pool works for local test servers.

```silk
import std.git.smart_http { Service }
import std.git.remote
import std.git.refs { ObjectId }
import std.git.pack { Limits }
import std.git.objects
import std.text
import std.http
import std.http.https
import std.http.pool
import std.mem.allocator { AllocRef }
import std.io

fn printHead(a: AllocRef, address: str, output: &mut [u8], temp: &mut [u8], delta: &mut [u8]) -> i32 {
  var client = https.pool(a, http.Options.defaults(), pool.Limits.defaults())
  var service = match Service.new(a, address) { .Ok(s) => s, .Err(_) => { return 1 }, }
  var caps = match service.discover(&mut client) { .Ok(c) => c, .Err(_) => { return 2 }, }
  var prefixes: [1]str = { "HEAD" }
  var listing = match service.lsRefs(&mut client, caps, prefixes[..]) {
    .Ok(m) => m, .Err(_) => { return 3 },
  }
  var offset: usize = 0
  var head: Option<ObjectId> = .None
  while (true) {
    var row = match remote.nextRef(listing.body(), caps, &mut offset) {
      .Ok(r) => r, .Err(_) => { return 4 },
    }
    match row {
      .None => { break },
      .Some(r) => { if (text.eq(r.name, "HEAD")) head = r.object },
    }
  }
  var wanted = match head { .Some(id) => id, .None => { return 5 }, }
  var wants: [1]ObjectId = { wanted }
  var haves: [1]ObjectId = {}
  var response = match service.fetchPack(&mut client, caps, wants[..], haves[..0], 1, 16777216) {
    .Ok(r) => r, .Err(_) => { return 6 },
  }
  var pack = match response.open(a, Limits.defaults(), output, temp, delta) {
    .Ok(p) => p, .Err(_) => { return 7 },
  }
  var obj = match pack.read(&wanted, output, temp, delta) {
    .Ok(o) => o, .Err(_) => { return 8 },
  }
  var commit = match objects.commit(obj) { .Ok(c) => c, .Err(_) => { return 9 }, }
  io.println(commit.message)
  return 0
}
```

`Service.new` takes the repository base URL without user info, query or fragment. The helper sends protocol v2 headers, checks status and response media types and rejects redirects and encoded responses. By default no credentials are added. For an authenticated endpoint construct `Service.authorized(a, address, value)` with an HTTPS address and the complete Authorization field value. Each request includes that field and no redirects are followed. The service stores a private copy in ordinary allocator memory. Avoid logging it. For a custom authentication scheme use `remote.lsRefsRequest`, `fetch.request` and your transport's header policy.

- `caps.canFetch()` checks the fetch capability. A positive depth also requires `caps.canShallow()`. Use depth zero for the entire requested history. `haves` lets the server omit objects available locally. The client asks for self-contained packs, even for incremental requests.
- `fetch.receive(a, caps, body, maxPackBytes)` and `service.fetchPack` reassemble the binary pack, discard progress, reject fatal sideband messages and record at most 65,536 shallow boundary IDs. `response.shallow()` borrows these IDs. Keep the response alive for the duration of any open pack.
- Set the HTTP pool's body limit independently of the reassembled pack limit. Call `response.open` before trusting `response.packBytes()`. Verification checks content integrity. Verify expected IDs, ancestry and reference policy separately.
- When `caps.canFilter()` is true, use `service.fetchFiltered(&mut client, caps, wants, haves, depth, filter, maxPackBytes)` or `fetch.requestWithFilter(a, caps, wants, haves, depth, filter)`. Choose `fetch.Filter.NoBlobs` to browse names without file contents, `fetch.Filter.BlobLimit(n)` to omit blobs at least `n` bytes long or `fetch.Filter.TreeDepth(0)` for commit history only. A filtered pack resolves its own delta chains but can reference omitted objects. For example, a tree lookup may return a file ID whose payload needs a separate request. Server policy determines whether direct ID requests are allowed.
- The implementation sends `done` in one round. Thin packs, deepen-relative updates, external packfile URIs and protocol v0/v1 fetches are unsupported.
