# Command lines

Build one `CliSpec<T>` at compile time and use it for parsing, help text and shell completion. See [the typed example](../../examples/cli_app/main.vel) for long options, short names, default values, positional arguments and errors.

## Shell completions

```vel
import std.cli
import std.cli.completion
import std.mem.system { SystemAllocator }
import std.io

struct Args { pub file: str, pub quiet: bool }

const SPEC = static {
  cli.builder<Args>("demo-tool", "demo")
  |> cli.opt(.file, { .longName = "file", .shortChar = 'f', .valueName = "NAME" })
  |> cli.opt(.quiet, { .longName = "quiet", .shortChar = 'q' })
  |> cli.build()
}

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = sys.syncAllocRef().asAllocRef()
  var commands: [2]cli.CommandEntry = { { "push", "" }, { "pull", "" } }
  var script = match completion.script<Args>(a, SPEC, commands[..], completion.Shell.Bash) {
    .Ok(buf) => buf, .Err(_) => { return 1 },
  }
  io.print(script.asStr())
  return 0
}
```

Select `Shell.Bash`, `Shell.Zsh` or `Shell.Fish` and source the output in the corresponding shell. Pass an empty slice if the CLI has no subcommands. `completion.render` accepts a runtime table of flags. The generated scripts offer top-level commands, long and short flags and filename fallback. They do not query the executable or interpolate help strings. Use ASCII letters, digits, underscores, hyphens and dots in names. The first character must be alphanumeric or underscore. Short options use one ASCII letter or digit.

## Progress

Use `std.cli.progress.Progress.new(a, style, label, unit, total, nowNs)`. Pass a monotonic timestamp such as `std.env.monotonicNs()` on construction, update and finish. A zero total indicates an unknown amount of work. Use `expect(total)` when the size becomes available.

- `Style.standardError(a)` chooses live mode on a terminal unless `TERM=dumb`. It respects `NO_COLOR`. Use a `std.io.FdWriter.new(2)` for stderr. Live mode redraws at most every 80 ms by default. Use short labels to avoid terminal wrapping.
- `Style.new(Display.Plain)` writes one line on finish. `Display.Off` suppresses all output. The caller owns the writer.
- `reach(writer, value, nowNs)` sets the counter. `advance(writer, delta, nowNs)` adds with saturation. `Unit.Bytes` displays binary sizes, throughput and an estimated time remaining when possible.
- `finish(writer, summary, nowNs)` closes the step and writes its final line. `abandon(writer)` clears a visible live line. A successful return of false means no write was needed. Drop performs no I/O.
