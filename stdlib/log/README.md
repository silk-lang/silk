# Logging

Use `std.log` to emit an event immediately or `std.effects` to describe an
event you can run later. Both use the ambient `Logger`. The code that logs
needs no I/O handle or `? Logger` requirement.

```silk
import std.effects
import std.log

fn main() -> i32 {
  var ready = effects.log("ready")
  log.info("starting")
  run ready
  return 0
}
```

On Linux, macOS and Windows, this prints `INFO starting` followed by
`INFO ready` on stdout. The default `StandardLogger` sends warnings and
errors to stderr. To include debug and trace events on stdout, provide
`StandardLogger.new().withLevel(LogLevel.Trace)`. Freestanding and WASI
targets are silent by default and omit wall-clock timestamps.

## Choose a destination for one run

The logger is selected when the effect runs. The previous provider resumes
when the scope ends, including for calls from plain functions.

```silk
import std.effects
import std.log { LogField, LogLevel, Logger }

struct Counts { warnings: i32 }

impl Logger for Counts {
  fn minLevel(self: &Self) -> LogLevel { return LogLevel.Warn }

  fn emit(self: &mut Self, level: LogLevel, msg: str, fields: []const LogField) {
    if (level == LogLevel.Warn) { self.warnings += 1 }
  }
}

fn main() -> i32 {
  var counts: Counts = { 0 }
  var event = effects.logWarning("retry")
  run event |> Effect.provide(&mut counts)
  return counts.warnings == 1 ? 0 : 1
}
```

The provider receives the level, message and typed fields before formatting.
Copy borrowed data if you keep it beyond `emit`. For structured events, use
`effects.logFields(level, msg, fields)` or the immediate `log.infoFields`
and `log.infoWith` helpers. `effects.log` and `effects.logInfo` are equivalent.
Other lazy helpers include `logTrace`, `logDebug`, `logWarning`, `logError`
and `logAt`. Logging an error leaves the effect successful.

## Built-in providers

- `WriterLogger.new(&mut writer, level)` writes plain text to any
  `std.io.sink.Writer`. It flushes after each event and ignores write failures.
- `MemoryLogger.new(alloc, level)` owns its captured records.
  `JsonBufLogger.new(&mut buf)` appends newline-delimited JSON to a byte buffer.
- `ScopedLogger` adds fields, `FilterLogger` adjusts the threshold and
  `NullLogger` discards events.
- On native targets, `StderrLogger` keeps stdout clear for program output
  and `JsonLogger.toFd(fd)` sends newline-delimited JSON to a file descriptor.

See the [nested provider test](tests.silk) for structured logging to a writer
inside a memory capture.
