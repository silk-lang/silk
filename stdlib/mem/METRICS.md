# Measuring allocations

Wrap the allocator used by the operation you want to measure. Snapshots copy
the current totals. The wrapper allocates no storage of its own.

```silk
import std.mem.metrics { MeteredAllocator }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }
import std.collections { ByteBuf }

fn main() -> i32 {
  var backing = SystemAllocator.new()
  var measured = MeteredAllocator.new(&mut backing)
  {
    var buf = match ByteBuf.fromStr(unsafe { AllocRef.from(&mut measured) }, "bench") {
      .Ok(value) => value,
      .Err(_) => { return 1 },
    }
    if (measured.snapshot().liveBytes != buf.cap()) return 2
  }
  var report = measured.snapshot()
  if (report.live != 0 || report.peakLive != 1) return 3
  return 0
}
```

Keep the wrapper and its backing allocator alive until all objects using
them have been dropped. Use one wrapper per thread. Pass the most recent
successful layout to every resize or free. A call to `reset()` clears the
counters only when `live` is zero and returns whether the reset succeeded.

The counts describe logical requests at the wrapper boundary. They exclude
allocator overhead, internal copies and zero-sized blocks.

- `acquired`, `released`, `live` and `peakLive` count blocks.
- `liveBytes` and `peakBytes` track the current and peak requested sizes.
  `growthBytes` sums initial sizes and positive size changes.
- `reallocations` counts successful reallocations between nonzero sizes,
  even when the pointer stays the same. `inPlaceResizes` counts successful
  nonzero in-place resizes. `resizeMisses` counts refused in-place requests.
  To release a block, use `free` or `realloc` to zero.
- `failures` counts allocation and reallocation errors. These leave the live
  totals unchanged. If a cumulative counter reaches its limit and would
  overflow, it stays at the maximum and `saturated` becomes true.
