# Finding files

Use [`std.fs`](mod.silk) for single paths, directory listings and file I/O. Use [`std.fs.glob`](glob.silk) to search a trusted tree with a [compiled path pattern](../text/README.md#comparing-and-matching-text).

```silk
import std.fs.glob
import std.mem.system { SystemAllocator }
import std.io

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = sys.allocRef()
  var files = match glob.scan(a, ".", "stdlib/**/*.{silk,md}", glob.Options.defaults()) {
    .Ok(list) => list,
    .Err(_) => { return 1 },
  }
  var paths = files.asSlice()
  for (var i: usize = 0; i < paths.len; i++) io.println(paths[i].asStr())
  return 0
}
```

Run the example from the repository root. The result owns the relative paths and sorts them in ascending byte order. Use `scanPattern(a, root, &pattern, options)` to reuse a pattern across several roots.

- Default scans return regular files and skip wildcard matches for dot names. Set `includeHidden` to include them. A literal leading dot matches in either mode. Set `onlyFiles` to false to also report matching directories and symlinks.
- Use relative UTF-8 patterns with slash separators. Negation and absolute search paths are unsupported. Invalid UTF-8 names encountered during matching produce a pattern error.
- Traversal uses an explicit stack and prunes directories when the compiled pattern rules out a match below them. The default `maxEntries` budget is one million directory entries. Every entry listed counts, even when filtered out. A single directory listing is allocated before the budget check.
- The scanner checks directory entries with `lstat` and skips descent into symbolic links. Use a trusted base and stable tree. A path may change between checking and opening it. This API provides no filesystem isolation.

## Reading parts of a file

`File` of [`std.fs.reading`](reading.silk) keeps a regular file open. `readAt(offset, buffer)` returns fewer bytes than asked only at the end of the file. There is no position that readers share, so threads can use one `File` at once, for example through an `Arc`. `stat()` returns the size and the times as they are now. `File.open` returns `IoError` for a directory or a pipe and never waits for the other end of one. An HTTP server can [send parts of a file](../http/README.md#send-files).
