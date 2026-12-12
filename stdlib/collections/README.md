# Collections

Import `Vec`, `ByteBuf`, `HashMap`, `HashSet`, `Id` and `ColumnList` from `std.collections`. Owned containers use `new(a)` or `try withCapacity(a, count)` and release storage on drop. Keep the allocator alive for the lifetime of the container. Borrowed keys such as `str` must stay alive and unchanged while present. Growth can invalidate every reference into a container.

- `reserve(n)` budgets **additional** entries. `Vec.reserveExact(n)` avoids geometric growth. `truncate(n)` drops the suffix, `clear()` retains storage and `shrinkToFit()` releases unused capacity.
- `Vec.fromSlice(a, values)` and `pushSlice(values)` copy elements of Copy types. For owned elements use `append(&mut source)` to move them, leaving source empty. `insert(index, value)` allows an end insertion. A larger index consumes the value and returns `.Ok(false)`. Use `remove` for ordered removal or `swapRemove` to fill the gap from the last slot.
- `HashSet.insert` returns true for a new key. `remove` returns true for a key that was present. Map and set capacity counts slots. `slot(i)` on a set returns a borrowed key or None. Scan from zero to `cap()` without mutation. Hashing follows `std.hash`. Use public fields for reflected struct keys and keep all fields participating in hashing immutable while stored. On optimized x86-64 direct builds [a compiler issue](../../tools/stdlib/README.md) affects the previous value returned by `HashMap<str, u8>.insert`. Read and copy the old value with `get(&key)` before insertion. Check the insertion result for allocation errors and ignore its `.Ok` payload.
- `std.collections.slice` provides in-place unstable `sort`, `reverse`, `lowerBound`, `upperBound` and first-match `binarySearch`. Sort and search accept numbers or strings. Their `By` variants take a function comparing two references and returning `std.mem.ops.Ordering`. Use the same ordering for sorting and searching. Float NaNs compare equal and sort last.
- `std.mem.intern.StringInterner` owns one copy of each unique string. `intern(text)` returns a pool-local `Id<str>`, `lookup(text)` does no allocation and `resolve(id)` borrows the stored text. IDs do not identify their pool. Never mix IDs from different pools.

## Column storage

`ColumnList<T>` stores each field of a nonempty Copy struct in a contiguous column. Use plain row structs with public fields. The list reserves one allocation with the same size as an array of rows, including padding. Read a whole row with `get`, update with `set`, or access a column by field name and element type. A mismatched type yields None.

```vel
import std.collections { ColumnList }
import std.mem.allocator { AllocRef }
import std.mem.layout { AllocError }

pub struct Point {
  pub x: f32,
  pub y: f32,
};

fn shifted(a: AllocRef, p: Point) -> Result<ColumnList<Point>, AllocError> {
  points := ColumnList<Point>.new(a);
  try points.push(p);
  match points.columnMut<f32>(.x) {
    .Some(xs) => { xs[0] += 1.0; },
    .None => {},
  };
  return .Ok(points);
}
```

`pushId` returns a typed 32-bit row number. `Id<T>.fromIndex` checks the range and reserves 0xffffffff for `Id<T>.none()`. Existing row numbers survive growth. Removing a row shifts later rows, so update any stored links.
