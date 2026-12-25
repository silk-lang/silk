# Effect compiler design

An ahead-of-time optimiser for programs that use the [`effect`](https://effect.website) library,
written in Silk. It reads JavaScript and TypeScript modules and writes JavaScript that behaves the
same and does less work at run time. Code it cannot prove safe to change is copied unchanged.

## Pipeline

```
source -> syntax.parser -> sema.scope -> sema.api -> passes.* -> emit.printer -> JavaScript + source map
```

| Layer | Modules | Role |
| --- | --- | --- |
| `base` | `util` | Allocation wrappers that abort on out-of-memory |
| `syntax` | `lexer`, `ast`, `parser` | Lossless, immutable tree. Erasable TypeScript is one `Erase` leaf |
| `sema` | `scope`, `members`, `api` | Name resolution, captures, facts about effect's API |
| `passes` | `gen/*`, `match_`, `option`, `hoist`, `fuse*`, `pipe`, `strip`, `ts/*` | Register fragments in `Rewrites`; never edit the tree |
| `emit` | `rewrite`, `printer`, `sourcemap` | Copies source verbatim, applying fragments |
| `runtime` | `helper` | Text of the `$fx` JavaScript module, generated from Silk |
| `driver` | `discover`, `pool`, `project`, `cache` | Files, threads, version detection, caching |

Imports point only downwards in this table's order (`base` lowest). Silk rejects cycles.

## Rewrites

- A pass claims a node with `cx.rw.replace(node, prec, frag)`. The first claim wins.
- A fragment refers to original nodes with `frag.expr(id, minPrec)`. Rewrites inside them still apply,
  so passes compose without ordering their output. Never copy source text of an expression by hand.
- `prec` is the binding strength of the text produced. Parentheses follow from it and from the position, so an argument
  or the condition of an `if` gets none.
- Module-level declarations go to `cx.rw.tail` and are only `function` declarations or `var x`.
  Both exist before the module body runs, which import cycles depend on. The one statement added elsewhere is
  described under F8.
- Names come from `cx.fresh(base)`. The helper namespace is `$fx`; set `cx.rw.needsHelper`.

## What "behaves the same" means

Preserved: results, failures and full causes, order of user code and side effects, finalizers,
interruption, services and references, spans, re-running and sharing effect values, module
initialisation order, and with default options the exact places where fibers yield to each other.

May change: text of JavaScript stack frames, see F8, `toString`/`inspect` output of
an effect, how often a custom `Scheduler.shouldYield` or `Tracer.context` hook is called, code whose
property getters interrupt the fiber evaluating them, and when a library call throws that is given values its
types forbid.

Rewrites that move yield points are correct in every other respect and run only with `--relaxed-scheduling`,
see "Fusion".

## Generators

`Effect.gen`, `Effect.fnUntraced` and `Effect.fn` bodies become, in order of preference:

1. **Frame** (`passes.gen.frame`): a static step function `switch`ing over `this.pc`, locals in slots of a
   shared frame class. All generators share one hidden class, so the run loop stays monomorphic.
2. **Lifted generator** (`passes.gen.lift`): the generator moves to module level with its captures as
   parameters, run by the same driver, `yield*` becoming `yield`. Used when a yield sits inside `try` or
   another construct a frame does not support.
3. Unchanged.

Rules for moving a body (L) and building a frame (F):

- **L1** a captured binding is never assigned after its declaration.
- **L2** its declaration ends before the generator starts. A `const` that is being initialised by the
  expression containing the generator does not qualify.
- **L3** no `#private`, `super`, `new.target`, direct `eval` or `arguments`.
- **L4** module-level names are referenced directly, never passed: imports are live.
- **L5** `this` is `undefined` in `Effect.gen`, read from the options object at run time in its `self` form,
  and the receiver of the call for `fn` and `fnUntraced`.
- **F1** no yield inside `try` or in the scope of `using`.
- **F2** `for...of` closes its iterator on `break`, `return`, an outer `continue` and a throw in the body, but
  never when a yielded effect fails or is interrupted.
- **F3** destructured and default parameters are evaluated in the first step.
- **F4** parameter slots are never written, since re-runs copy them. Locals are initialised before use.
- **F5** a local used by a nested function is reloaded into a `const` of its original name in the block that
  creates the function, so nested code, including nested sites, always reads the original name. If such a
  local is assigned after its declaration, use a lifted generator.
- **F6** operands and assignment targets evaluated before a yield are saved before it.
- **F7** the step's `this` is the frame, so user `this` is read from a slot.
- **F8** steps and lifted generators are named after the user's function, for stack traces. The function is `load$1`, as
  `load` is mostly taken, and `var steps$2 = /* @__PURE__ */ $fx.named(load$1)` after the import of the helper takes the
  suffix off its `name`. Nothing depends on that statement: steps that an import cycle calls earlier only lack the
  name, and as nobody reads the variable, bundlers can still drop unused steps. Source maps list the same names,
  for bundles that rename functions. Engines ignore `name` for the `next` frame of a generator, and Bun for the
  generator's own frame.

  Measured and left out: creating each step on first use as a method `{ load(v) { ... } }.load`. It also names generator
  frames on Bun, but creating an effect takes 8% longer there.

An operand not proven to be an effect goes through `$fx.y(x)`, which handles every iterable.

## Schemas

A schema built from constants inside a function is built once, but only where it goes straight to a parser of the
library, as in `Schema.decodeUnknownEffect(Schema.Struct({ ... }))(input)`. The library tells schemas apart by
identity, for example to name the definitions of a JSON Schema, so one that is returned or stored stays as it is.

## Callbacks

A function passed by reference is read once where the original expression read it and called with one argument
and no receiver: `Effect.map(e, obj.method)` never becomes `obj.method(v)`.

## Fusion

`passes.fuse` does the work of several operations of the run loop in one:

- Adjacent `map`, `as`, `asVoid`, and `tap`, `flatMap` or `andThen` with an `Effect.sync` or `Effect.succeed`
  written in place share one callback (`fuse_step`, `fuse_chain`). So does an `Effect.sync` or `Effect.succeed` they start from.
  Of single stages only `tap` is changed.
- `Effect.all` of one to four effects in an array or object literal, without options, runs from a step function
  on a frame (`fuse_all`).
- Adjacent `provideService` become one `$fx.provide`.

Rules for sharing a callback:

- **S1** the run loop looks for an interrupt between two stages, and a callback can interrupt its own fiber. So at
  most one of the callbacks contains a call of unknown code, `new`, an assignment or the like.
- **S2** the value of `as` and `succeed` is evaluated once, when the effect is made, in the order written.
- **S3** a callback is taken apart only if it is an arrow function whose parameter is a plain name. It gets a block
  of its own, so callbacks do not see each other's names. Blocks that `return` can only come last, and
  those with a `var` or a function declaration are left alone.
- **S4** a function given by name is called only if it is a function of this file or of the library.
- **S5** an effect that was no `Exit` does not become one, since the library starts fibers only for the others.
- **S6** an expression that contains a `yield*` of the generator around it is left alone, because it was split.

The stages of a run go into one of them, the host. The others are erased, or for data-first calls replaced by their
first argument, and the pipe pass prints what remains.

Measured and left out, because the gain was within the noise: a single `flatMap` or `andThen` to `map`. `Effect.when` to
a conditional was slower with many call sites. Not sound: `provide(Layer.succeed(K, v))` to `provideService`, as
other modules can read `Layer.CurrentMemoMap` from the context.

## Never done

Hoisting or merging Layers (memoised by identity), replacing `Effect.fn` with `fnUntraced`, evaluating
`succeed(x).map(f)` early, fusing `map` into `matchCause` or `catch` over `mapError`, collapsing `forEach`
into one loop, dropping or adding parameters of callbacks whose `length` effect reads.
