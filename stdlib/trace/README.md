# Application tracing

Record structured events, timed intervals and numeric counters. Open the exported Chrome Trace Event JSON in Perfetto. The example writes a trace to standard output.

```silk
import std.trace { Recorder, Attribute, SpanContext, Event, EventKind, TraceError }
import std.time { Instant }
import std.collections.bytes { ByteBuf }
import std.mem.allocator { AllocRef }
import std.mem.system { makeSystemAllocator }
import std.io

fn measure(rec: &mut Recorder) -> Result<bool, TraceError> {
  var start = Instant.now()
  var ctx = try SpanContext.root(true)
  var fields: [2]Attribute = {
    Attribute.ofStr("source", "main.silk"),
    Attribute.ofUint("lines", 240),
  }
  var event = Event.new(EventKind.Instant, "compiler", "loaded")
  event.context = .Some(ctx)
  try rec.record(&event, fields[..])
  try rec.counter("compiler", "lines remaining", 240)
  return rec.complete("compiler", "load", start, fields[..])
}

fn main() -> i32 {
  var sys = makeSystemAllocator()
  var a = AllocRef.from(&mut sys)
  var rec = Recorder.new(a)
  match measure(&mut rec) {
    .Err(_) => { return 1 },
    .Ok(_) => {},
  }
  var out = ByteBuf.new(a)
  match rec.appendJson(&mut out) {
    .Err(_) => { return 2 },
    .Ok(_) => {},
  }
  io.print(out.asStr())
  return 0
}
```

## Recording

- `Recorder.new(a)` uses the process ID, thread track 0 and a 16 MiB limit on retained event bytes. `Recorder.withTrack(a, pid, tid, limit)` accepts explicit track IDs and a byte budget. The JSON wrapper, allocator capacity and temporary encoding can exceed this budget.
- Each recorder has one writer. Give each worker a distinct track and call `merge(&worker)` after joining. Merge appends a copy in insertion order, preserves timestamps and leaves the source unchanged. Failed merges leave both recorders unchanged.
- `instant`, `complete` and `counter` capture monotonic time. For explicit timestamps, assign `start` and `duration` on an `Event` and call `record`. Timestamps use Chrome microseconds with nanoseconds retained in the fractional part. Tracks must use a common clock.
- `Attribute` reuses `std.log.LogField`. Each event accepts up to 64 fields with unique, nonempty string keys. Counter events require numeric values. Text must be valid UTF-8. Floating-point values must be finite. When a context is attached, `traceparent` is reserved for its header value.
- `record` encodes immediately, so input strings and field storage need only live through that call. `len()` counts retained events. `dropped()` counts single-event storage failures, including `Full`. Invalid arguments return an error before writing. `clear()` resets the data and counters while retaining capacity.
- `TraceLogger.new(&mut recorder, level)` implements `std.log.Logger` and maps severity to instant-event categories such as `log.warn`. Inspect the adapter's `failed()` count after logging. The adapter skips events below the threshold.
- `appendJson(&mut buffer)` appends one complete snapshot. `writeJson(&mut writer)` exports directly to a writer, leaving flushing to the caller. Neither call consumes the recorded events. For OpenTelemetry traces, logs and metrics, use the [OTLP/HTTP exporter](OTLP.md).

## Perfetto binary traces

Use `std.trace.perfetto.Recorder.new(a, sequence, limit)` for native TrackEvent protobuf packets. The [runnable example](../../examples/trace/perfetto.silk) writes them to stdout. Redirect stdout to a file ending in `.pftrace` and open it with Perfetto.

- Allocate a nonzero sequence ID for each writer. Call `track(uuid, name, kind)` once for each track, assigning nonzero UUIDs unique across the trace. Pass the returned track to `record`. Give each numeric counter its own `TrackKind.Counter` track and one numeric attribute per sample. The track name identifies the series. Unsigned values above signed 64-bit range use double precision.
- Use `TrackKind.Events` for instants and complete intervals. Record intervals in timestamp order and use separate tracks for overlapping work. Keep all producers on the same monotonic clock. The output uses relative timing with no wall-clock synchronization.
- `asBytes()` borrows the retained packets until the next mutation. Concatenate complete snapshots from independent writers to combine tracks. A failed write rolls back the descriptor or entire event, including both packets for an interval. The byte limit covers retained packets. Scratch buffers and capacity can exceed it.

## W3C propagation

Give `parseTraceparent(value)` a single HTTP traceparent field after removing surrounding whitespace. It checks lowercase hex, separators, version and nonzero IDs. For future versions it reads the standard prefix and skips opaque extension fields. On invalid input start a fresh root. A remote context is untrusted and cannot establish authorization.

Use `ctx.child()` to preserve the trace ID and flags while assigning a fresh span ID. Root and child generation use OS randomness. `traceparent(&ctx)` returns a 55-byte version 00 value. Keep it alive while using its borrowed `asStr()` output. Contexts are passed explicitly. The sampled bit is available through `sampled()`, and the caller chooses whether to record. This module does not automatically attach context to HTTP requests.
