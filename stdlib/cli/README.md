# Command lines

Build one `CliSpec<T>` at compile time and use it for parsing, help text and shell completion. See [the typed example](../../examples/cli_app/main.silk) for long options, short names, default values, positional arguments and errors. Text points into the arguments, so the struct names its lifetime: `struct Args<'a> { file: str<'a> }`.

The option names are hashed and the defaults are laid out during compilation. Parsing copies the defaults and spends one lookup per option, whatever the number of options, and it does not allocate. A spec holds up to 256 options. A default that does not parse as the type of its field is a compile error.

## Option tables

Use `std.cli.table` when a command line does not fit a struct: options that repeat, whose order matters, that take a prefix such as `-Idir`, or that pass through to another tool. The Silk compiler reads its own arguments this way.

```silk
import std.cli.table as cli { Name, Table }
import std.io

enum Flag { Include, Output, Verbose }

const NAMES: [_]Name<Flag> = {
  { "-I", .Include, .JoinedOrNext },
  { "-o", .Output, .Next },
  { "--output", .Output, .Value },
  { "--verbose", .Verbose, .Nothing },
}
const FLAGS: Table<Flag> = static { cli.names<Flag>(NAMES[..]) |> cli.table() }

fn show(args: &[str]) -> bool {
  var scan = FLAGS.scan<str>(args)
  while (true) {
    match scan.next() {
      .Done => { return true },
      .Option(flag) => {
        match flag {
          .Include | .Output => { io.println(scan.value) },
          .Verbose => { io.println("verbose") },
        }
      },
      .Word => { io.println(scan.raw) },
      .Separator => {},
      .Missing(_) | .Unknown => { return false },
    }
  }
  return true
}
```

| `Takes` | Accepted spellings |
| --- | --- |
| `Nothing` | `--trace` |
| `Maybe` | `--color`, `--color=never` |
| `Value` | `--root dir`, `--root=dir` |
| `Next` | `-target triple` |
| `Joined` | `-std=c23` |
| `JoinedOrNext` | `-Idir`, `-I dir` |

An exact name wins over `name=value`, which wins over the longest prefix. After `--`, every argument is a `Word`. `scan.at` is the index of the next argument, `scan.rest()` the arguments that are left, and `scan.name()` the spelling from the table. `scan` accepts a slice of `str` or `ByteBuf`. `Table.find` looks up one exact name, such as a subcommand.

## Shell completions

```silk
import std.cli
import std.cli.completion
import std.mem.system { SystemAllocator }
import std.io

struct Args<'a> { pub file: str<'a>, pub quiet: bool }

const SPEC = static {
  cli.builder<Args>("demo-tool", "demo")
  |> cli.opt(.file, { .longName = "file", .shortChar = 'f', .valueName = "NAME" })
  |> cli.opt(.quiet, { .longName = "quiet", .shortChar = 'q' })
  |> cli.build()
}

fn main() -> i32 {
  var sys = SystemAllocator.new()
  var a = sys.allocRef()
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

### Wrappers and forwarded arguments

Use `cli.parsePrefix<T>(spec, args, &mut consumed)` for a wrapper with a
fixed positional list. It stops after the last positional. Pass the remaining
`args[consumed..]` to the wrapped command. This keeps its help and permission
flags local to that command. For instance, `silk x SOURCE TASK --help` requests
the task's help. `silk x --help` requests the launcher's help.

For a parser built with `cli.table`, use `std.cli.help` inside a static block.
`usage` accepts command forms, `section` formats topics, and `options` checks
documented spellings against the parser's name table. `finish` returns the
compiled help text. See `compiler/src/driver/compiler_help.silk` for examples.
