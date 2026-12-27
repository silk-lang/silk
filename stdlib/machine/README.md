# State machines

`std.machine` turns a chart written as one literal into a checked machine. The chart is a constant: mistakes in it are compile errors, and its graph is known before the program runs. Running it needs no thread and no clock, so it behaves the same in a server, in a UI and in a test.

```silk
import std.machine as machine { seconds }
import std.mem.allocator { AllocRef }
import std.mem.system { SystemAllocator }

enum State { Cart, Charging(u32), Paid(u64), Declined }
enum Event { Add(u32), Checkout, Charged(u64), Failed, Retry }
enum Task { Charge(u32) }
struct Order { total: u32 }

const CHECKOUT = machine.define<State, Event, Order, Task>({
  .id = "checkout",
  .states = {
    .Cart = {
      .on = {
        .Add(price) = |m| { m.context.total += price },
        .Checkout = |m| m.context.total > 0 ? .To(.Charging(1)) : .Reject("the cart is empty"),
      },
    },
    .Charging(attempt) = {
      .invoke = |m| .Charge(m.context.total),
      .after = { { seconds(30), .To(.Declined) } },
      .on = {
        .Charged(receipt) = |m| .To(.Paid(receipt)),
        .Failed = |m| attempt < 3 ? .To(.Charging(attempt + 1)) : .To(.Declined),
      },
    },
    .Declined = { .on = { .Retry = .To(.Charging(1)) } },
    .Paid = { .final = true },
  },
})

fn main() -> i32 {
  var system = SystemAllocator.new()
  var order = CHECKOUT.start(system.allocRef(), {})
  if (order.can(.Checkout)) return 1
  order.send(.Add(40))
  order.send(.Checkout)
  order.send(.Charged(7))
  return order.isDone() && order.isIn(.Paid) ? 0 : 2
}
```

States, events and tasks are ordinary enums, so the names in a chart are checked and `match` works on all of them. A state holds the data that only makes sense while it is active, here the attempt. The context holds the rest. States, events and tasks must be Copy. The context can be anything.

`Context` and `Task` can be left out: `machine.define<State, Event>({ ... })`. A fifth type says what the machine [emits](#emitted-events).

## Transitions

`.on` maps events to what happens. Write `.To(state)` for a plain transition, or a function when there is something to decide or do. A key can name the payload of its event and of its state, and every function below the key sees those names. `.Failed | .Declined = ...` answers several events at once, and `_ = ...` all that are not listed.

A function gets the running machine `m`. It can change `m.context`, and returns one of these. A function that returns nothing means `Stay`.

| Result | Meaning |
| --- | --- |
| `.To(state)` | Leave the current state and enter this one, even when it is the same state again |
| `.ToAll({ a, b })` | Enter several states at once, each in a region of its own. Whether they can be active together is checked when the program compiles |
| `.Stay` | Handled, nothing moves |
| `.Update(state)` | Replace the data of an active state. Its timers and task go on |
| `.Reject(why)` | Refuse the event. `send` returns `.Rejected(why)` |
| `.Ignore` | Not handled here. The parent is asked next |
| `.History(state)`, `.DeepHistory(state)` | Return to the child that was active when this state was left, or to all levels below it |

`m` is a `machine.Running<State, Event, Order, Task>`: the actor, lent for the step. It has the methods of the `Actor` that `start` returns, but cannot be moved, replaced or kept. Functions that several transitions share take it like this:

```silk
fn canPay(m: &machine.Running<State, Event, Order, Task>) -> bool { return m.context.total > 0 }
fn addTax(m: &mut machine.Running<State, Event, Order, Task>) { m.context.total += m.context.total / 10 }
```

`Running` and `Actor` are different types, so a function that takes an `Actor` does not accept `m`. The other way round there are two methods: with an actor of your own, call `canPay(order.view())` and `addTax(order.running())`.

`m.send(event)` queues an event until the step is over. `m.perform(task)` asks for work. `m.sendAfter(delay, event)` sets a timer that outlives the state, and `m.cancel(id)` removes it. `m.stop()` and `m.fail(why)` end the machine as soon as the function has returned: no state is entered after that and no event is handled.

A state can also have:

- `.after`: transitions that are taken once the state has been active for a while.
- `.always`: a transition that is tried on entry and after every step. A state that always moves on is a choice.
- `.entry` and `.exit`: functions that run when the state is entered or left.
- `.invoke`: a task that runs while the state is active.
- `.final`: reaching it finishes the parent, whose `.done` is taken. At the top level it finishes the machine.
- `.tags` and `.description`: words for the program (`m.hasTag("busy")`) and for readers of the graph.

## Hierarchy and regions

`.states` nests states, one of which is active: `.initial`, or the first one listed. `.regions` nests states that are active side by side. An event goes to the active leaf in every region first and then to the parents, until one handles it.

A transition leaves and enters only what lies between the state that owns it and its target. Their closest common parent stays, and so do regions the target is not in.

The chart itself takes `.on`, `.after` and `.entry` too. It is not a state, so a function in its `.entry` or `.after` names a second parameter that means nothing: `.entry = |m, _| { ... }`.

`.invariants` are conditions the context meets after every step, the last one included. When one is broken the machine stops with `.Failed(.Invariant(name))`.

## Time and tasks

An actor never waits and never does I/O. `advance` moves its clock and fires what comes due, and `nextDeadline` says when that is. `nextAction` hands out the work, oldest first:

- `.Perform(task)`: do this once.
- `.Start { id, task }`: a state with `.invoke` was entered. Report the result with `complete(id, event)`.
- `.Stop(id)`: the state was left. Results that still arrive are dropped.

## Running on fibers

`std.machine.live` does all of that with the Silk runtime. Tasks are handled by one `effect fn`, which may return an event for the machine. Leaving a state interrupts its task.

```silk
effect fn work(task: Task) -> Option<Event> ? Runtime {
  match task {
    .Charge(sum) => {
      run sleepMs(200)
      return .Some(sum < 1000 ? .Charged(1) : .Failed)
    },
  }
}

const inbox = expectOk(Inbox<Event>.new(a, 16))
run play(&mut order, &inbox, work)
```

When actors have tasks of other types, or when something else should hear what is emitted or recorded, use `playAll`:

```silk
const workers: [2]Worker = { live.worker(work), live.worker(carry) }
run playAll(&mut folder, &inbox, { .workers = &workers, .news = .Some(news.clone()) })
```

Any fiber can `run inbox.send(event)` on a clone of the inbox, or `run inbox.sendTo(ref, event)` for a spawned actor. `play` returns when the machine is done or the inbox is closed. On a `WorkStealingScheduler` it has to run in a fiber, as with `blockOn`. The runtime keeps the time, so a test on `LocalScheduler` runs thirty seconds at once.

## Actors

The actor that `start` returns is a value like any other: keep it in a struct, return it, move it. It can start other machines. They belong to it, stop with it and handle one event at a time. `.actors` names the tasks that are done this way, so the rest of the chart asks for them like for any other work:

```silk
enum Step { Sending(u32), Sent }
enum Sign { Chunk(u32), Finish }
enum Progress { Bytes(u32) }
struct File { id: u32 }

const UPLOAD = machine.define<Step, Sign, File, None, Progress>({
  .id = "upload",
  .initial = .Sending(1),
  .states = {
    .Sending(part) = {
      .on = {
        .Chunk(size) = |m| {
          m.emit(.Bytes(size))
          return .To(.Sending(part + 1))
        },
        .Finish = .To(.Sent),
      },
    },
    .Sent = { .final = true },
  },
})

enum Phase { Ready, Syncing }
enum Change { Add(u32), Moved(u32), Arrived(u32), Sync }
enum Job { Upload(u32) }
struct Folder { bytes: u32, files: u32 }

const FOLDER = machine.define<Phase, Change, Folder, Job>({
  .id = "folder",
  .actors = {
    .Upload(id) = |m| {
      m.spawn(&UPLOAD, { .id = id }, {
        .name = "upload",
        .emit = |up, news| match news { .Bytes(n) => .Some(.Moved(n)) },
        .done = |up| .Arrived(up.context.id),
      })
    },
  },
  .on = {
    .Moved(n) = |m| { m.context.bytes += n },
    .Arrived(id) = |m| { m.context.files++ },
  },
  .states = {
    .Ready = { .on = { .Add(id) = |m| { m.perform(.Upload(id)) }, .Sync = .To(.Syncing) } },
    .Syncing = { .invoke = |m| .Upload(1) },
  },
})
```

`m.perform(.Upload(7))` starts an actor that lives as long as the machine. As the `.invoke` of a state it stops when the state is left. The functions behind the context turn what the actor does into events of its parent: `.emit` what it tells, `.done` its end, `.failed` a failure. A failure nobody asked for fails the parent too.

`spawn` returns a `Ref`, a small value that can be kept in a context and sent in an event:

- `m.sendTo(ref, event)` queues an event for that actor. It is false when the actor is gone.
- `m.find<Sign>("upload")` looks up a running actor by its name, wherever it is in the tree. A name can be used by one actor at a time.
- `m.ref()` is the machine itself. Send it along to get an answer.
- `m.actor(&UPLOAD, ref)` lends a spawned actor as a `Running`, to read it or to run it by hand. `m.dismiss(ref)` stops a child.

All actors of a tree share one clock. `advance`, `nextDeadline`, `store.save` and `explore.walk` cover them without further code. `spawn` also works outside `.actors`, but an actor that `.actors` does not list cannot be saved, because nothing says how to bring it back.

## Emitted events

`m.emit(value)` tells whoever listens. For a spawned actor that is its parent, through `.emit`, or directly when both use one type. For the first actor it comes out of `nextAction` as `.Emit(value)`.

## Watching

`inspect` starts a record of everything that happens in an actor and in those it spawned. Without it nothing is recorded and nothing is slower.

```silk
folder.inspect()
folder.send(.Add(7))
var log = Trace.new(a)
_ = try log.follow(&mut folder)
const picture = try log.mermaid()
```

`log.mermaid()` is a sequence diagram for Markdown, with a column for every actor. `log.text()` has one line for every entry, such as `30s  upload  enters Sent`. `folder.nextSeen()` hands out the entries themselves.

## Graphs

`std.machine.graph` draws a machine. It includes the transitions inside functions, because the compiler reads them.

- `graph.svg(a, &CHECKOUT)`: a finished picture that follows the light or dark theme of the reader. `graph.svgOf(a, &order)` marks the active states.
- `graph.mermaid(a, &CHECKOUT)` and `graph.dot(a, &CHECKOUT)`: text for Markdown and Graphviz.
- `graph.model(a, &CHECKOUT)` and `graph.modelOf(a, &order)`: the names, labels and edges, to draw something else.
- `xstate.json(a, &CHECKOUT)` from `std.machine.xstate`: a config for XState 6 and the Stately editor. Conditions, functions and tasks appear in it by name.

An edge that a function may or may not take is marked as conditional. Labels also name the tasks a transition performs, the actors it spawns and the events it emits or sends.

## Exploring

`std.machine.explore` tries a list of events in every state that can be reached, with the real functions, the real context and waiting as one more step.

```silk
const events: [3]Event = { .Add(5), .Checkout, .Failed }
const walk = try explore.walk(a, &CHECKOUT, {}, &events, 1000)
if let .Some(index) = walk.to(.Declined) {
  const steps = try walk.path(a, index)  // Add(5), Checkout, then wait
}
```

`walk.broken()` finds the shortest way to a broken invariant. `isComplete` is false when the limit ended the walk early.

## Saving

`store.save(&order, a, &mut bytes)` writes an actor with its timers, its running tasks and the actors it spawned, and `store.load(a, &CHECKOUT, bytes)` continues it. No entry function runs again, and tasks that were running are asked for again under the same id. Take every `nextAction` before saving.

States, events, tasks and the context of a saved machine hold no text (`str`): a loaded actor may outlive the bytes. Use an enum for a fixed set of texts, or a number that the program looks up. A machine with text can still be spawned, but then the actors around it cannot be saved either.

A chart has a `.version`. After raising it, read an old save with the old types and choose where to go on:

```silk
const old = try store.read<OldState, OldEvent, OldOrder>(a, bytes)
var order = CHECKOUT.startAt(a, { .total = old.context.total }, .Cart)
```

`store.peek(bytes)` tells the machine and version without the types. `actor.snapshot(a)` and `machine.resume(a, &snapshot)` do the same without bytes.

## Cost

A chart is a table the compiler fills in, so nothing is built at run time. An event looks at the active states and their parents only, however many states the chart has, and allocates nothing unless a queue or the timers have to grow. A transition between two plain states next to each other takes the short way, about 20 ns.

Setting and firing a timer costs more with the logarithm of how many there are. Actors at rest cost nothing: the tree knows which one has the next timer.
