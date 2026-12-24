# State machines

Use `std.machine` to build a deterministic transition table from two enum types. The [flat example](../../examples/state_machine/protocol.silk) finishes its pipeline with `machine.build()`. To keep hierarchy and terminal flags for an actor, finish with `machine.chart()`. For compile-time reachability and shortest paths, finish with `explore.walk()` and get the same chart from `walk.chart`.

```silk
import std.machine
import std.machine.actor { Actor }
import std.machine.explore
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }

enum State { Online, Waiting, Sending, Closed }
enum Event { Send(u32), Ack, Close }

const WALK = static {
  machine.builder<State, Event>("connection")
  |> machine.initial(.Online)
  |> machine.entry(.Online, .Waiting)
  |> machine.child(.Online, .Sending)
  |> machine.on(.Online, .Close, .Closed)
  |> machine.on(.Waiting, .Send, .Sending)
  |> machine.on(.Sending, .Ack, .Waiting)
  |> machine.terminal(.Closed)
  |> explore.walk()
}

fn main() -> i32 {
  var system = SystemAllocator.new()
  var a = AllocRef.from(&mut system)
  var conn = match Actor<State, Event>.withCapacity(a, WALK.chart, 4) {
    .Ok(value) => value,
    .Err(_) => { return 1 },
  }
  match conn.send(.Send(7)) {
    .Ok(_) => {},
    .Err(_) => { return 2 },
  }
  match conn.dispatch() {
    .Some(step) => { if (!step.handled) return 3 },
    .None => { return 4 },
  }
  if (!conn.isIn(.Sending) || !conn.isIn(.Online)) return 5
  if (WALK.handlerCount(.Close) != 2) return 6
  return 0
}
```

## Hierarchy

- `entry(parent, state)` declares the default child. Declare each additional child with `child(parent, state)`. On entry, including the initial state, default children are followed down to a leaf. If `initial` is omitted the first declared state is used.
- A matching row on the active leaf wins. Otherwise the nearest ancestor with a matching row handles the event. The compiler expands the rows into a flat table so runtime dispatch takes one indexed lookup. Use `chart.spec` with `machine.stepTag`, `machine.step` and `machine.canStep`. Keep state data in application context. Transitions select tags and do not supply state payloads.
- `terminal(state)` ends the whole chart. A terminal leaf has no inherited handlers. The compiler rejects duplicate rows, multiple parents, duplicate or missing entry children, cycles, terminal parents and outgoing terminal rows.
- A chart has one active leaf. Parallel regions, history states and transition actions are outside this model.

## Mailbox, time and effects

`Actor<S, E>.withCapacity(a, chart, n)` reserves storage for a FIFO and a sorted timer list. Together they can hold at most `n` events. Events must be Copy. Enqueuing and dispatch allocate no memory. Access an actor from one owner at a time.

- `send(event)` appends to the mailbox. `peek()` and `discard()` allow application guards before dispatch. `dispatch()` consumes one event and reports its payload, old and new state tags, and whether a row matched. An unhandled event leaves the state unchanged. A terminal transition clears outstanding work and subsequent sends return `Closed`.
- `sendAfter(delayNs, event)` returns a timer ID for `cancel(id)`. Timers survive ordinary state changes. The clock starts at zero and only moves via `advanceTo(nowNs)`. This moves due timers into the mailbox after earlier mail, in deadline order and FIFO order for ties. A zero delay still requires an advance. Use `nextDeadline()` to schedule wakeups externally. Timer insertion and cancellation are linear in pending timer count.
- `run<C>(budget, &mut context, perform)` invokes `perform` once per consumed event, including unhandled events. The callback takes `&mut C` and `Delivery<S, E>` and returns `Option<E>`. Replies join the tail of the queue while the machine remains active. The return value counts deliveries. Check `pending()` for unfinished work. Use explicit dispatch for multiple replies or fallible effects.
- `snapshot(a)` returns an independent runnable copy including queued events, clock, timers and timer IDs. Keep any referenced payload data alive across both actors. Application context and external effects remain the caller's responsibility. Snapshots are in memory only.

## Durable snapshots

Use `import std.machine.store` and call `store.append(&conn, &mut out)` with a `ByteBuf`. Restore one complete record with `store.restore(a, WALK.chart, 4, out.asStr())`. Both return a `Result`. An error restores the output length or discards the incomplete actor. The [example](../../examples/state_machine/checkpoint.silk) writes the snapshot to stdout.

The MessagePack array contains a versioned header, timers in descending deadline and ID order, then ready events in FIFO order. The caller supplies capacity. Checkpoints preserve the logical clock and the highest issued timer ID, including cancelled IDs. The decoder checks chart name, active leaf, terminal status, deadlines, ID uniqueness, event types and capacity. Use distinct chart names for incompatible revisions. The format carries no transition table, effect state or authentication.

Use copyable [MessagePack-compatible](../schema/msgpack.silk) payloads. Avoid nested options that both encode as nil. Strings in restored events borrow the input. Keep the bytes alive and immutable for the lifetime of the actor and any delivered events.

## Exploration and interchange

`explore.walk()` computes shortest paths at compile time by breadth-first search. `get(i)` enumerates reachable leaves in discovery order, with ties broken by event declaration order. For parents, `distance`, `outgoing` and `pathTo` use the first reachable descendant. Supply a mutable slice of `TagOf<E>` to `pathTo`. Its successful return value is the length of the used prefix. `handlerCount(event)` counts reachable leaves that handle that event. Exploration considers every event tag possible, independent of payloads, application guards and timers.

`std.machine.xstate.appendJson(&mut buffer, chart)` appends a flat XState configuration to a `ByteBuf`. Leaf names become state keys and event names become event types. Parent transitions are expanded so terminal leaves remain root final states. The export omits groups, event payloads, queued work and application logic. It supports export only. See [tests.silk](tests.silk) for complete examples of replay, snapshots, feedback and export.
