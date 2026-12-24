# Time

Use `std.time` for clocks, elapsed durations, and Unix timestamps. Its
`std.time.civil` exports include Gregorian dates (years 0000 through 9999)
and RFC 3339 parsing and formatting. A `Timestamp` pairs signed Unix
seconds with nanoseconds from 0 through 999,999,999.

## Time zones

Import `std.time.zone` separately. The application supplies TZif bytes, a
POSIX rule string, or a fixed offset with a label. A zone borrows the input.
Keep it alive and unchanged while using the zone or its abbreviations.
Parsing and lookup need no allocation, host database, or global TZ setting.

```silk
import std.time.zone { Zone, ZoneError }
import std.time.civil { Date, Timestamp }

fn meeting(tzif: &[u8], day: Date) -> Result<Timestamp, ZoneError> {
  var zone = try Zone.parse(tzif)
  return zone.resolve(day, 9, 30, 0, 0, .Reject)
}
```

- `lookup(unixSeconds)` returns seconds east of UTC, the daylight flag and
  the time zone abbreviation. `offsetAt` returns just the offset.
  `toLocal(timestamp)` also gives the date and clock fields.
- `resolve` rejects skipped local times with `NonexistentTime`. For a repeated
  time, `.Reject` returns `AmbiguousTime`. Choose `.Earlier` or `.Later` to
  select an instant. Nanoseconds round-trip unchanged.
- `Zone.fixed(20700, "NPT")` uses seconds east of UTC. POSIX spells offsets
  west of UTC, so `Zone.fromPosix("NPT-5:45")` is equivalent.

## Coverage and limits

TZif versions 1 through 4 are supported on the Unix timescale. Leap-second
records are rejected. Parsing validates table sizes and indices, transition
order, flags, and printable, terminated abbreviations. Lookup uses binary
search on the 64-bit table when present. Type zero applies before the first
transition. `transitionCount` and `transitionAt` enumerate explicit entries
only.

After the final transition a nonempty POSIX footer supplies recurring
rules. With no transitions it applies throughout. With no footer rule the
final recorded offset continues indefinitely, or type zero if the table is
empty. These projections cannot anticipate future law changes.

Daylight rules need explicit start and end dates, for example
`EST5EDT,M3.2.0,M11.1.0`. Supported forms are month/week/weekday, Julian
`Jn` excluding leap day, and zero-based ordinal `n` including leap day.
Transition clocks are local wall time before the change, with signed
hours through 167. Unsupported syntax or a footer inconsistent with the
final recorded type returns an error.
