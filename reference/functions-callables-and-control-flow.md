# Functions, callables, and control flow

Silk functions have locally readable contracts, evaluate calls in a fixed order, and use explicit
control transfers. Named functions and anonymous callable expressions produce first-class callable
values. `if`, `while`, and `match` provide structured selection and repetition without truthiness,
implicit exception flow, or hidden ownership transfers.

Effect construction, execution, and channels are defined by [effects and execution](effects-and-execution.md)
and [Effect contracts](effect-contracts.md). This page describes the ordinary function and
control-flow behavior shared by eager and effect bodies. Moves, borrows, captures, and cleanup are
defined by [ownership and borrowing](ownership-and-borrowing.md).

## Terminology

- A **named function** is a module-level `fn` or `effect fn` declaration.
- A **function item** is the callable value denoted by naming a function without calling it.
- An **anonymous callable expression** defines a callable body at its expression site without
  declaring an importable name.
- A **callable** is a value that may be invoked with an ordered list of arguments.
- A callable's **invocation mode** is shared reusable `fn`, exclusive reusable `mut fn`, or
  consuming `once fn` access to its captured environment.
- A **section** is a callable produced by supplying a trailing suffix of a named function's
  arguments while leaving one or more leading parameters unsupplied.
- A **control transfer** is `return`, `break`, `continue`, typed failure propagation, or another
  operation that exits the current region without ordinary fallthrough.
- A **reachable path** is a possible route through the body that has not already returned, failed,
  diverged, broken, or continued.
- A **guard** is the optional boolean expression between a match pattern and `=>`.
- **Coverage** is the set of possible nominal-union variants, structural-union members, or
  scalar-enum members handled by a
  match's arms.
- **Narrowing** gives a value a more precise type within one proven branch without changing its
  declared type outside that branch.

## Function declarations, calls, and returns

### FUNC-001 — Every named function has a locally readable contract

**Status:** Confirmed

Every parameter declares its type. Omitting a result annotation declares `()`, not an inferred
result. For an effect function, the declared success, failure, and requirement channels describe
the Effect produced by calling it.

An ordinary or Effect function may prefix an owned parameter name with `mut`. This creates mutable local
storage for the transferred value without changing the callable's parameter type or identity.
Borrowed parameters use `&` or `&mut` and do not accept the binding-level `mut` prefix. Service and
interface operations describe contracts rather than local storage, so their parameters do not
accept it either.

```silk
struct LoadError {}

service Store {
  effect fn load(id: i32) -> i32 ! LoadError ? &Store
}

fn notify(message: string) {
}

effect fn load(id: i32) -> i32 ! LoadError ? &Store {
  return run Store.load(id)
}
```

`notify` has result type `()`. Calling `load` has result
`Effect<i32 ! LoadError ? &Store>`. The compiler checks bodies against those declarations without
using later callers to enlarge or replace them.

**Boundary:** A named function cannot omit a result annotation and later return another type. An
effect function cannot originate a failure or requirement omitted from its declared channels.
Generic parameters may make parts of the contract abstract, but they remain explicit declaration
parameters rather than caller-driven rewriting of the signature.

**Diagnostics:** Unknown parameter or result types receive their ordinary type diagnostic. A
non-unit return from an omitted result contract receives the return mismatch described by
RETURN-001. Undeclared Effect failures and requirements report the channel diagnostics defined by
EFF-009 and EFF-011.

**Evidence:** [effect-function contracts](effect-contracts.md#eff-008--an-effect-function-declares-the-contract-of-its-returned-effect),
[omitted unit results](effect-contracts.md#eff-010--omitting-the-result-annotation-declares-unit),
[omitted channels](effect-contracts.md#eff-011--omitted-channels-have-fixed-empty-meanings).

### FUNC-002 — Ordinary functions execute eagerly and effect functions construct lazily

**Status:** Confirmed

Calling an ordinary `fn` executes its body immediately. Calling an `effect fn` captures its supplied
arguments and constructs one Effect whose complete body executes only when run.

```silk
fn increment(value: i32) -> i32 {
  return value + 1
}

effect fn incrementLater(value: i32) -> i32 {
  return value + 1
}
```

`increment(41)` is `42`. `incrementLater(41)` is `Effect<i32>`; `run incrementLater(41)` is `42`.

**Boundary:** The `effect fn` spelling changes execution timing, not the meaning of `return` or the
declared success type. Returning an Effect from an ordinary function does not make that function
lazy: eager setup still runs before the returned Effect is constructed.

**Diagnostics:** Calling either declaration is valid. Using `Effect<A>` where `A` is required must
report the type mismatch defined under EFF-002. Ignoring the constructed Effect as a statement
reports `SEM0087` under STMT-001.

**Evidence:** [Effect construction](effects-and-execution.md#eff-001--calling-an-effect-function-constructs-an-effect),
[eager setup](effects-and-execution.md#eff-005--an-ordinary-function-can-construct-a-deferred-effect).

### FUNC-003 — An inline directive tells the optimizer how to inline a function

**Status:** Confirmed

```silk
@inline
fn isSmall(value: i64) -> bool {
  return value >= -1024 && value < 1024
}

@inlineAlways
fn tag(value: i64) -> u8 {
  if isSmall(value) { return 1 }
  return slowTag(value)
}

@inlineNever
fn slowTag(value: i64) -> u8 {
  if value < 0 { return 2 }
  return 3
}
```

An ordinary function can carry one inline directive, written on its own line before the
declaration. `@inline` asks the optimizer to prefer inlining the function into its callers.
`@inlineAlways` asks it to inline the function into every caller it can, whatever its size.
`@inlineNever` asks it never to inline the function, which keeps a rarely taken path out of its
callers. `@cold` also never inlines the function, and tells the optimizer that calls to it are
rarely reached, so the branches leading to such a call are laid out and register-allocated as the
unlikely ones. The directive takes no arguments and does not change what the function computes.

A function without a directive that takes a parameter written as a callable type (`fn(A) -> B`) or
as an `Effect<...>` is treated as if it carried `@inline`. Such a function, like `Effect.map`,
mostly calls its argument, and inlining it lets the optimizer run that argument's code in place.
Its own `@inlineNever` or `@inlineAlways` still decides.

`@optimizeSize` is written alongside any of these and builds the function for small code whatever
the build's profile: its LLVM definition carries `optsize` and `minsize`. It suits cold setup code,
table builders and generic growth paths in an otherwise speed-optimized WebAssembly module.

**Boundary:** The directive is a request to the optimizer. A debug build compiles each module apart,
so a call into another module is not inlined there. A recursive call is never inlined into itself.
A `static fn`, an `extern` or `export` function and an interface or service operation take no
inline directive.

**Diagnostics:** An inline directive with arguments reports `SEM0235`. The directive on a `static`,
`extern` or `export` function or on an operation reports `SEM0236`. A second inline directive on one
function is not supported.

**Current compiler:** Aligned. The function's LLVM definition carries `inlinehint`,
`alwaysinline` or `noinline`.

**Evidence:** `corpus/native/function-inline-clauses`, `corpus/invalid/function-inline-clauses-invalid`,
`failureSlotsEndOnTheirCallsSuccessEdge`.

A function, including a `static fn` or a linked function, can carry `@allow("unused")` to
suppress its unused-declaration warning. Constants and linked statics also accept it. An unknown
warning name, an empty list, or a repeated warning name reports `SEM0235`. Repeating the
directive reports `SEM0250`. Writing it on an operation or an `impl` reports `SEM0236`.

### FUNC-004. A trace directive observes the execution of a function body

**Status** Candidate

`@trace` opens an observation span on a runtime `fn`, `effect fn` or method with a body. Its optional
literal arguments are `name`, `kind` and `args`. An effect function opens its span when
its body starts running. See [TRACE-002](tracing.md#trace-002-function-spans) for the accepted kinds,
argument capture and exit behavior.

### CALL-001 — A call evaluates each argument once from left to right

**Status:** Confirmed

A call evaluates its callable expression once, then evaluates supplied arguments once in source
order from left to right. Only after the arguments complete are their values bound to parameters and
the target body entered.

```silk
fn first() -> i32 { return 1 }
fn second() -> i32 { return 2 }
fn combine(left: i32, right: i32) -> i32 { return left * 10 + right }

pub fn main() -> i32 {
  return combine(first(), second())
}
```

`first()` completes before `second()`, and both complete before `combine` begins. The result is
`12`.

**Boundary:** If evaluating an earlier argument traps, propagates a typed failure, or otherwise
transfers control, later arguments do not begin. Argument evaluation order never changes to match
parameter ownership, optimizer preference, or target ABI order.

A pipeline has its own related order: it evaluates its completed left expression before evaluating
the callable expression on the right, as defined by PIPE-001.

**Diagnostics:** Evaluation order is behavior rather than a validity condition. Each invalid
argument receives its own expression, ownership, failure, or requirement diagnostic at that
argument. A control transfer prevents execution of later arguments but does not suppress independent
compile-time diagnostics in their source.

**Evidence:** callable application specification.

### CALL-002 — Calls satisfy the declared positional parameter contract

**Status:** Confirmed

A full invocation supplies one compatible argument for every positional parameter. Arguments bind
to parameters by ordinal; names at the call site do not reorder them. Silk performs no implicit
numeric conversion, truthiness conversion, or ownership-mode conversion to make an argument fit.

```silk
fn subtract(left: i32, right: i32) -> i32 {
  return left - right
}

pub fn main() -> i32 {
  return subtract(10, 3)
}
```

The result is `7`, with `10` bound to `left` and `3` to `right`.

Supplying a nonempty trailing suffix may construct a section instead of invoking the body under
CALLABLE-002. Supplying too many arguments is always invalid. Supplying no arguments to a function
that declares parameters neither invokes it nor creates a redundant section; name the function item
directly.

**Boundary:** `subtract(10, true)` is invalid rather than converting `true`. Passing an affine
binding to an owned parameter requires explicit `move`; passing a fixed array to a slice parameter
requires an explicit borrow. Parameter `mut` affects only the callee's local storage and never
weakens either transfer rule.

**Diagnostics:** Too many arguments or another non-section arity mismatch reports `SEM0007`.
Incompatible argument types report `SEM0012` at the argument. Applying a non-callable reports
`SEM0075`. A redundant empty call of a unary function reports `SEM0078`; invalid ownership uses the
corresponding `OWN` diagnostic.

**Evidence:** [call semantic diagnostics](https://github.com/silk-lang/silk/blob/bbab200c9fb9c17c1611436cb031f45f4d0e8fb7/bootstrap/packages/compiler/src/Diagnostic.ts),
callable specification,
[parameter ownership](ownership-and-borrowing.md#call-001--parameter-types-determine-ownership-transfer-or-borrowing).

### CALL-003 — A method call is the receiver-first spelling of one member

**Status:** Confirmed

`receiver.member(args)` calls the inherent receiver method `member` of the receiver's nominal
type. It names the same statically selected member as `Type.member(receiver, args)` and
`receiver |> Type.member(args)` (PIPE-001): no callable value is created, nothing is dispatched at run time,
and the three spellings share one contract, one declaration, and one rename.

```silk
pub struct Counter { value: i32 }

impl Counter {
  pub fn read(self: &Self) -> i32 { return self.value }
  pub fn take(self: Self) -> i32 { return self.value }
}

pub fn main() -> i32 {
  let value = Counter { value: 14 }
  let direct = Counter.read(&value)
  let piped = &value |> Counter.read
  let method = value.read()
  return direct + piped + method
}
```

The declared parameter zero decides how the receiver is passed: `self: &Self` takes a shared loan of
the receiver place, `self: &mut Self` an exclusive loan that requires a `mut` binding, and
`self: Self` consumes the place or takes an rvalue as it is. Nothing is written in front of the
receiver; the explicit spellings `Type.member(&value, ...)` and `Type.member(move value, ...)`
remain available. A callable field of the same name is applied instead, and an rvalue chains:
`Counter { value: 42 }.take()` consumes the temporary.

A receiver whose type is a reference `&T` or `&mut T` to a nominal type calls that type's receiver
methods through a reborrow of its referent, for parameter zero only. `self: &Self` takes a shared
reborrow, which an exclusive reference also permits. `self: &mut Self` takes an exclusive reborrow,
which requires an exclusive reference but not a `mut` binding: the binding is not written, its
referent is. The reborrow is exactly the explicit `Type.member(&mut counter, ...)` (BORROW-005): it
lasts for the call and suspends the reference for that time, and a method returning a reference
tied to `self` extends the reborrow to that result's uses. A `self: Self` method reads the referent
as `counter.*` would: a Copy referent is copied (OWN-002), and an affine referent cannot be moved
out of a borrow.

```silk
pub struct Counter { value: i32 }

impl Counter {
  pub fn read(self: &Self) -> i32 { return self.value }
  pub fn bump(self: &mut Self) -> () { self.value = self.value + 1 }
}

fn step(counter: &mut Counter) -> i32 {
  counter.bump()
  return counter.read()
}

pub fn main() -> i32 {
  let mut value = Counter { value: 41 }
  return step(&mut value)
}
```

`step` reborrows `counter` exclusively for `bump` and shared for `read`; each reborrow ends with its
call, so `counter` stays usable and `main` reads 42.

A receiver method named without a call is a bound method value: the section whose only capture is
the receiver, taken under the same declared mode, awaiting the member's parameters after `self`.

```silk
pub struct Counter { value: i32 }

impl Counter {
  pub fn read(self: &Self) -> i32 { return self.value }
  pub fn add(self: &Self, other: &Self) -> i32 { return self.value + other.value }
}

pub fn main() -> i32 {
  let value = Counter { value: 40 }
  let other = Counter { value: 2 }
  let read = value.read
  let add = value.add
  return read() + add(&other) - 40
}
```

`read` has type `fn() -> i32` and holds a shared loan of `value` until its last use; `add` has type
`fn(&Counter) -> i32`. A `&mut Self` receiver binds a `mut fn` that needs a `mut` binding and an
exclusive loan, and a `Self` receiver moves the place into a `once fn` that drops the receiver if it
is never invoked. The bound value lowers and executes as `Counter.read` sectioned over its first
parameter would.

**Boundary:** Apart from the reference reborrow above, a receiver is never dereferenced or coerced:
`boxed.read()` on a `Box<Counter>` does not reach `Counter.read`, and a reference to a reference is
not reborrowed twice. The reborrow applies to the receiver only. Any other argument that is an
exclusive reference is forwarded with `&mut` (BORROW-005); `counter.add(other)` with
`other: &mut Counter` reports `OWN0003` at `other`. An associated function without a receiver is not a value member, called or
not: `value.zero()` and `value.zero` are rejected. A borrowed receiver of a bound value must be a
place: `Counter { value: 1 }.read` without a call is rejected because the section would outlive
the temporary. A receiver of a generic parameter type resolves only through the parameter's bounds
(INTF-007) and does not bind: `value.print` without a call is rejected.

**Diagnostics:** Calling or naming an associated function on a value reports `SEM0198`. An unknown
member keeps the field diagnostic `SEM0027`. Receiver ownership uses the ordinary loan and move
diagnostics (`SEM0057`, `OWN0001`); a view of a borrowed temporary receiver used after its statement
reports `OWN0019` at the use (BORROW-006). Through a reference receiver, the diagnostics are those
of the explicit spelling: a `self: &mut Self` method called through a shared reference reports
`SEM0058` as `&mut counter` does, a `self: Self` method on an affine referent reports `OWN0012`, and
an outstanding loan of the referent that conflicts with the reborrow reports `OWN0010`.

**Evidence:** [method call semantics](https://github.com/silk-lang/silk/blob/bbab200c9fb9c17c1611436cb031f45f4d0e8fb7/bootstrap/packages/compiler/src/ExpressionAnalysis.ts),
method-call specification,
reference receiver tests,
[inherent members](modules-names-and-visibility.md#name-005--a-nominal-qualifier-exposes-only-its-associated-items).

### RETURN-001 — `return` exits with a value compatible with the declared result

**Status:** Confirmed

`return expression` evaluates the expression once and exits the current function or Effect body
with that value. The value must be compatible with the declaration's result or success type. Silk
does not infer a different result from the returned expression and does not insert numeric or Effect
conversions.

```silk
fn absolute(value: i32) -> i32 {
  if value < 0 {
    return -value
  }
  return value
}
```

Every reachable path through a non-unit body must reach a compatible `return` or another terminal
operation such as a typed failure or divergence. `return` without an expression is equivalent to
`return ()` and is valid only for a unit result. A unit body may fall through its closing brace,
which produces `()`.

```silk
fn notify() {
  return
}

fn alsoNotify() {
}
```

**Boundary:** Falling through a body declared to return `i32` is invalid. Returning
`Effect<i32>` from a body declared to produce `i32`, or returning `i32` from a body declared to
produce `Effect<i32>`, is a type mismatch; neither direction runs, wraps, or flattens automatically.

**Diagnostics:** Reachable non-unit fallthrough reports `SEM0130` at the closing boundary. An
incompatible returned expression reports `SEM0129` at that expression with the declared and actual
types. More specific union or representation diagnostics may explain those specialized joins.
Effect-specific examples are recorded under EFF-002.

The contract is semantic: a trailing return is unnecessary when no reachable path can fall through.

**Evidence:** function syntax,
[Effect return semantics](effects-and-execution.md#eff-002--an-effect-body-returns-its-success-value),
unit fallthrough tests.

### RETURN-002 — An Effect block derives its contract from every reachable terminal

**Status:** Confirmed

The success and failure types of `effect { ... }` come from every reachable `return` and `fail` in
the deferred block. Equal return types remain that type; distinct joinable ordinary value types form
their canonical union; `never` contributes no success member. Source order never makes the last
written terminal override earlier branches.

```silk
fn later(flag: bool) -> Effect<bool | i32> {
  return effect {
    if flag {
      return true
    }
    return 42
  }
}
```

The block has success type `bool | i32`, not `i32`. A `fail` contributes its precise ordinary value
type to the failure row, including a value-kind generic type parameter. Terminals nested in an
`unsafe { ... }` statement count exactly like terminals at the block's top level.

**Boundary:** A surrounding expected `Effect` type does not discard a block terminal or coerce its
value. If the example were returned as `Effect<i32>`, the inferred `Effect<bool | i32>` would be
incompatible. A pair of return types with no legal finite representation cannot form a block result.

Capture analysis follows the same complete block traversal. A binding used only as the argument of
`Enum.value` is still captured when the Effect is constructed and read when it runs.

**Diagnostics:** An inferred union incompatible with the surrounding expected Effect reports the
ordinary union or type mismatch at that boundary. Return types with no legal join report `SEM0163`
at the offending terminal and identify the contributing types. A failure left unhandled at `run`
reports `SEM0066`; generic failure values are not dropped from that check.

**Evidence:** effect-block terminal specification,
[canonical join implementation](https://github.com/silk-lang/silk/blob/bbab200c9fb9c17c1611436cb031f45f4d0e8fb7/bootstrap/packages/compiler/src/Match.ts),
effect-block typing tests.

## Callable values and pipelines

### CALLABLE-001 — Naming a function produces a first-class callable value

**Status:** Confirmed

A resolved named function may be passed, returned, or bound without being invoked. A plain named
function has no captured environment and supports shared reusable invocation.

```silk
fn increment(value: i32) -> i32 { return value + 1 }

fn apply(transform: fn(i32) -> i32, value: i32) -> i32 {
  return transform(value)
}

pub fn main() -> i32 {
  return apply(increment, 41)
}
```

The result is `42`. Naming `increment` does not call it and does not require empty parentheses.

A generic function may be named with its type arguments and no argument list. The arguments fix
its type parameters, as they do in a call:

```silk
fn same<T>(value: T) -> T { return move value }

fn apply(transform: fn(i32) -> i32, value: i32) -> i32 {
  return transform(value)
}

pub fn main() -> i32 {
  let chosen = same<i32>
  return apply(same<i32>, 40) + chosen(2)
}
```

The result is `42`. The angles belong to the name only when they end the expression: the token
after the closing `>` starts a new line or cannot begin an operand, as a comma, a closing `)`, `]`
or `}`, and a statement keyword such as `return` cannot. An argument list after the angles makes a
call, and an operand on the same line, as in `a < b > c`, leaves both angles comparisons. The
instantiated name is an identifier or a module-qualified name, such as `shapes.same<i32>`.

**Boundary:** A function item must satisfy the expected parameter, result, and invocation-mode
contract. Two functions with the same visible callable signature may retain distinct concrete
identities for specialization; source cannot erase those identities merely by naming the structural
callable type. Safety is also part of that contract: an `unsafe fn(A) -> B` value still requires an
`unsafe` acknowledgement when its complete invocation occurs. A safe callable may satisfy an unsafe
callable parameter, but an unsafe callable cannot satisfy a safe one. Partial application preserves
the qualifier until the final invocation; constructing the section itself does not acknowledge the
eventual call. A struct field whose type is a callable contract, such as `f: fn(i32) -> i32`, names
no function and cannot store one; the struct takes a type parameter bounded by the contract instead,
as in `struct Handler<F: fn<'static>(i32) -> i32> { f: F }`. A parameter typed by a type argument
written as a callable contract, as in `keep<fn(i32) -> i32>(increment)`, is refused the same way;
leaving the type argument out lets the call infer the exact callable. A `let` annotated with a
callable contract keeps the exact callable and fixes the type parameters a generic function leaves
open, so `let identity: fn(i32) -> i32 = same` names `same` at `i32`.

**Diagnostics:** Applying a non-callable reports `SEM0075`, as does writing type arguments after a
name that is not a function. Type arguments of the wrong number report `SEM0051`. An incompatible
callable parameter,
result, or mode reports `SEM0076`. A plain `fn` or lambda passed where an `effect fn` is expected
reports it too and names the fix, `effect fn` or `effect |value| { ... }`; a plain `fn` that returns
the Effect without running it is accepted. A context that would erase a required concrete callable identity
reports `SEM0080` or the more specific represented-storage diagnostic. A parameter whose type
argument is a callable contract reports `SEM0018`.

**Evidence:** callable specification,
indirect-call tests,
[unsafe callable contracts](unsafe-intrinsics-and-targets.md#unsafe-002--ordinary-source-may-declare-a-caller-owned-unsafe-contract).

### CALLABLE-002 — Supplying a trailing argument suffix constructs a section

**Status:** Confirmed

Calling an `N`-parameter named function with `K` arguments, where `0 < K < N`, binds those arguments
to the trailing `K` parameters and returns a callable awaiting the leading `N - K` parameters.

```silk
fn combine(a: i32, b: i32, c: i32) -> i32 {
  return a + b + c
}

fn staged() -> i32 {
  let withThree = combine(3)
  let withTwoAndThree = withThree(2)
  return withTwoAndThree(1)
}
```

`combine(3)(2)(1)` invokes `combine(1, 2, 3)` and produces `6`. Every stage captures one contiguous
trailing suffix; sections do not leave holes, reorder parameters, or bind a leading parameter while
omitting a later one. The one leading capture is a bound method value (CALL-003), which captures
parameter zero and awaits the rest.

**Boundary:** Supplying all parameters invokes the function. Supplying none denotes no application;
use the function name as a callable value. Supplying more than the remaining arity is invalid.

A staged argument is captured by value. Staging an exclusive reference or slice therefore forwards
it as any by-value argument does (BORROW-005): `bump(&mut first)` reborrows it for the section's
lifetime and `bump(move first)` transfers it.

**Diagnostics:** Too many arguments report the ordinary arity diagnostic. A partially applied
callable used where its eventual result is required reports a type mismatch naming the remaining
callable contract. Capture ownership errors occur when the section is constructed; staging an
exclusive reference or slice without `&mut` or `move` reports `OWN0003`.

The compiler carries every remaining leading parameter and captured trailing argument through
semantic facts, TIR, MIR, and each execution engine. `combine(3)(2)(1)` therefore preserves both
source evaluation order and the final positional call `combine(1, 2, 3)`.

**Evidence:** [captured callable rule](ownership-and-borrowing.md#callable-001--named-functions-support-trailing-partial-application).

### CALLABLE-003 — Invocation mode describes access to the callable environment

**Status:** Confirmed

Callable contracts distinguish three modes:

| Contract          | Environment access | Reuse                  |
| ----------------- | ------------------ | ---------------------- |
| `fn(A) -> B`      | shared             | repeatable             |
| `mut fn(A) -> B`  | exclusive          | repeatable in sequence |
| `once fn(A) -> B` | consuming          | at most once           |

Shared callable access may satisfy an exclusive or consuming parameter, and exclusive access may
satisfy a consuming parameter. The reverse substitutions are invalid because they promise more
reuse than the supplied callable supports.

Invocation mode applies to the hidden environment, independently from the ownership modes of newly
supplied arguments. A shared callable may still accept an owned argument; a consuming callable may
accept a Copy argument while consuming one capture.

**Boundary:** A callable that moves an affine capture during invocation is `once` even if its
visible argument and result types are Copy. A callable that mutates an exclusive capture is `mut`
even when callers invoke it sequentially.

**Diagnostics:** An incompatible callable contract reports `SEM0076`. Invoking a callable without
the required shared, exclusive, or consuming access reports `SEM0077`; represented stored values may
use ownership diagnostic `OWN0014` for the same access violation.

**Evidence:** [callable ownership](ownership-and-borrowing.md#callable-002--invocation-mode-derives-from-access-to-the-callable-environment),
callable specification.

### ANON-CALLABLE-001 — An anonymous callable has one exact source identity

**Status:** Confirmed

An anonymous callable is a lambda: it defines its parameters, result, and body at an expression
site. A lambda that writes every parameter type and its result has exactly that contract; an
effectful one also writes any failure and requirement rows after its result, in the ordinary
Effect-contract positions.

```silk
fn apply(transform: fn(i32) -> i32, value: i32) -> i32 {
  return transform(value)
}

fn addOffset(offset: i32) -> i32 {
  return apply(|value: i32| -> i32 { return value + offset }, 40)
}
```

The anonymous expression in `addOffset` captures `offset` and has the visible contract
`fn(i32) -> i32`. Every accepted occurrence retains its own deterministic source identity and one
finite environment containing its implicit captures in first-reference order. Two textually
identical occurrences remain distinct, including when neither captures a value. An occurrence may
use type and row parameters declared by its enclosing function; each enclosing specialization
produces a corresponding finite anonymous target.

The source identity is not a declaration name. Anonymous callables do not enter module lookup,
imports, overload sets, or documentation as named functions. Writing a structural callable type
does not merge distinct occurrences or erase their targets and environments into a universal
closure representation or ABI.

**Boundary:** An expected callable type checks a written type for compatibility and does not rewrite
a conflicting one; it supplies only the types a lambda omits
([ANON-CALLABLE-002](#anon-callable-002--a-lambda-takes-omitted-types-from-where-it-is-used)). Anonymous callables cannot declare independent type parameters, name themselves, refer
to themselves recursively, carry declaration modifiers, or participate in overloads. An anonymous
body may be nested inside another anonymous body or an `effect` block, at any depth; it sees every
binder of the enclosing function: its lifetime, type and row parameters and `Self`. Invocation mode
is derived from captures under
[ANON-OWN-001](ownership-and-borrowing.md#anon-own-001--anonymous-captures-determine-environment-ownership-and-invocation-mode);
source does not spell `mut fn` or `once fn` when constructing the value.

**Diagnostics:** A written type that conflicts with the expected callable type receives a type
diagnostic at that contract part. A self-reference, independent type parameter, declaration
modifier, or overload use receives a semantic diagnostic at that unsupported construct.

**Evidence:** anonymous callable value specification,
anonymous semantic-fact specification,
anonymous generic-contract specification,
anonymous backend specification.

### ANON-CALLABLE-002 — A lambda takes omitted types from where it is used

**Status:** Confirmed

A lambda is an anonymous callable that may omit its parameter types and its result type. Each
omitted parameter type is the corresponding parameter type of the callable the context expects:
an annotated binding, a call parameter, or a pipeline target. An omitted result is the expected
result when the context fixes it, and otherwise the join of what the body returns.

```silk
fn apply(transform: fn(i32) -> i32, value: i32) -> i32 {
  return transform(value)
}

fn applyTwice<T>(mut transform: mut fn(T) -> T, value: T) -> T {
  let first = transform(move value)
  return transform(move first)
}

fn examples(offset: i32) -> i32 {
  let a = apply(|value| value + offset, 40)
  let b = applyTwice(|value| value + 1, 40)
  let positive: fn(i32) -> bool = |value| value > 0
  if positive(a) { return a + b }
  return 0
}
```

In a generic call, a lambda whose parameter types use binders the call has not inferred yet is
checked after the call's other arguments, so `applyTwice(|value| value + 1, 40)` types `value` as
`i32` from `40`. A lambda is otherwise an anonymous callable under
[ANON-CALLABLE-001](#anon-callable-001--an-anonymous-callable-has-one-exact-source-identity):
it has its own source identity, captures, and invocation mode, and its signature is fixed by the
check of its enclosing body. Inference adds no work to code that does not use lambdas.

An `effect` lambda, `effect |value| ...`, is an anonymous `effect fn`. When it omits its result, its
success, failure, and requirements are those of the Effect the context expects when the context
fixes them, and otherwise they are derived from its body as for an `effect {}` block
([RETURN-002](#return-002--an-effect-block-derives-its-contract-from-every-reachable-terminal)).
When it writes its result, its failure and requirements are the rows written after it, as in an
`effect fn` declaration, and none when it writes none.

```silk
pub enum Problem {
  TooSmall,
}

effect fn checked(value: i32) -> i32 ! Problem {
  if value < 10 { fail Problem.TooSmall }
  return value
}

effect fn written() -> i32 ! Problem {
  let check = effect |value: i32| -> i32 ! Problem { return run checked(value) }
  return run check(12)
}
```

```silk
import silk.core.effect { Effect }

effect fn next(value: i32) -> i32 {
  return value + 1
}

effect fn chained() -> i32 {
  return run next(1) |> Effect.flatMap(effect |value| run next(value))
}
```

A lambda without `effect` whose body returns an Effect is an ordinary function that returns that
Effect, so `|value| next(value)` continues `next(1)` exactly as the `effect` lambda above does. Both
satisfy the same `fn(i32) -> Effect<i32>` contract, and running either result runs `next(value)`
([EFF-001](effects-and-execution.md#eff-001--calling-an-effect-function-constructs-an-effect)).

**Boundary:** A lambda's inferred types must be nameable in a signature: a type that names a loan of
the enclosing body or a binder the enclosing call is still inferring cannot be inferred.

**Diagnostics:** A parameter or result type the context cannot supply reports `SEM0252` at the
parameter or lambda; writing the type, as in `|value: i32|`, resolves it.

**Evidence:** anonymous callable value specification.

### PIPE-001 — A pipeline into a call is that call with the left value first

**Status:** Confirmed

`value |> f(args)` is the call `f(value, args)`, for every callee form: a function, a qualified
member, an interface operation, or a receiver call, so `value |> recv.method(args)` is
`recv.method(value, args)`. Any other right side, such as a function name, a binding, or a grouped
expression, is a callable value the pipeline invokes with the left value: `value |> f` is `f(value)`.
Pipelines associate left to right.

```silk
fn add(left: i32, right: i32) -> i32 { return left + right }
fn multiply(left: i32, right: i32) -> i32 { return left * right }

pub fn main() -> i32 {
  return 2 |> add(3) |> multiply(4)
}
```

The expression groups as `(2 |> add(3)) |> multiply(4)`, which is `multiply(add(2, 3), 4)`, and
produces `20`.

The call is checked, evaluated, and owned exactly as the direct call it spells: the left value is its
first argument, so it is evaluated before the written arguments, and its ownership is that of the
callee's first parameter. To invoke the callable a call returns, group it: `value |> (make(1))`.

The left expression may be an explicit `&` or `&mut` borrow when the callee expects a borrowed view.

A pipeline never partially applies. `value |> f` passes exactly one argument, so `f` must take
exactly one parameter; for a callee with more, write the others in the call, as in
`value |> f(rest)`.

**Diagnostics:** A non-callable right expression reports `SEM0075`. A call with the wrong number or
type of arguments reports the same diagnostic as the direct call. A pipeline into a callable value
that takes more than one parameter reports `SEM0007` with both counts. Invalid transfer or borrowing of
the left value reports its ordinary ownership diagnostic.

**Evidence:** operator pipeline specification,
pipeline elaboration tests,
[pipeline ownership](ownership-and-borrowing.md#pipe-001--a-pipeline-applies-ordinary-leading-parameter-ownership).

## Conditionals, loops, and transfers

### IF-001 — `if` selects one branch using a boolean condition

**Status:** Confirmed

An `if` evaluates its condition exactly once. The condition must have type `bool`; Silk
has no truthiness conversion. A true condition executes the first arm, while a false condition
executes the `else` arm when present and otherwise continues after the statement.

```silk
fn choose(flag: bool) -> i32 {
  if flag {
    return 1
  }
  return 2
}
```

Only the selected arm executes. Chained `else if` uses the same rule in source order.

**Boundary:** An `if` in statement position produces no value; its branches are statement blocks,
and a value left at the end of one is an ignored result under STMT-001. An `if` whose `else` chain
ends in a final `else` may also be used as a value, as IF-002 describes.

Pattern-conditioned `if let Pattern = expression { ... }` tests and destructures a value while
introducing bindings only in the selected body. It remains distinct from ordinary boolean `if` and
does not add implicit matching to a boolean condition. See
[PATT-007](patterns-and-destructuring.md#patt-007--if-let-tests-one-refutable-pattern).

An `if` condition cannot be an integer, nominal value, Effect, or other implicitly converted value.
An Effect returning `bool` may be executed conditionally either inside the selected statement arm or
in the right operand of `&&` or `||`. In both forms its failures, requirements, and ownership follow
the ordinary enclosing execution contract.

**Diagnostics:** A non-boolean condition reports `SEM0011` at the condition and identifies its actual
type. An `if` without a final `else` in expression position reports `PAR0009` at the `if` keyword,
as IF-002 describes. Each arm retains its own
type, ownership, failure, and requirement diagnostics even though only one arm executes at runtime.

**Evidence:** conditional syntax,
conditional semantic facts,
short-circuit boundary.

### IF-002 — An `if` with a final `else` is a value

**Status:** Confirmed

An `if` whose `else` chain ends in a final `else { ... }` may appear wherever an expression is
expected: a binding initializer, a return operand, an argument, a match arm, or an operand of
another expression. Each branch is a value block under BLOCK-001, and the `if` produces the value
of the branch that runs. `else if` and `else if let` links chain in source order, so a chain is a
value only when its last link is a plain `else`.

```silk
fn sign(n: i32) -> i32 {
  let result = if n > 0 { 1 } else if n < 0 { -1 } else { 0 }
  return result
}
```

`if let Pattern = expression { ... } else { ... }` is a value in the same way. Its bindings are in
scope only in the first branch.

```silk
fn orZero(input: Option<i32>) -> i32 {
  return if let Option<i32>.Some { value } = move input { value } else { 0 }
}
```

The branch results join exactly like the arms of a match under MATCH-005: equal types keep that
type, views that differ only in region join into one view, distinct nominal types form a
normalized union, and a branch of type `never` contributes no member. An expected type, such as a
binding annotation or a parameter type, is supplied to every branch before it is analyzed, so
`let small: u8 = if flag { 1 } else { 2 }` types both literals as `u8`. Only the selected branch
runs, and a branch that transfers with `return`, `break`, `continue` or `fail` skips the rest of
the surrounding expression as a match arm does.

**Boundary:** An `if` without a final `else` is not a value, because the path where every condition
is false produces nothing. An `if` in statement position remains a statement under IF-001, even
when it has a final `else`, so the values of its branches are ignored results. Static bodies do
not evaluate `if` values.

**Diagnostics:** An `if` without a final `else` in expression position reports `PAR0009` at the
`if` keyword and suggests adding `else { ... }` or writing the `if` as a statement. Branch types
that cannot join report `SEM0049`, which names the branches of the `if` and notes that a block
ending in a statement such as `let` produces `()`, and a branch that does not match an expected type reports the
ordinary mismatch for that position.

**Evidence:** conditional expression parser, conditional expression checking in the semantic
pass, native corpus program
[`control-flow-values`](../corpus/native/control-flow-values/imports/flow/if_expression_values.silk).

### BLOCK-001 — A value block yields its last expression

**Status:** Confirmed

A block whose value is used, which is a match arm block of a match used as a value or a branch of
an `if` used as a value, runs its statements in order and then produces the value of its last
expression. The last expression is the value when its type is neither `()` nor `never`; a trailing
`if` with a final `else` in that place is itself checked as a value. The value is evaluated after
the block's other statements and before the block's locals are cleaned up, so it may move a block
local out but may not borrow one.

```silk
fn scaled(n: i32) -> i32 {
  return match n {
    0 => 0
    _ => {
      let doubled = n * 2
      doubled + 1
    }
  }
}
```

A block without such a last expression produces `()`, or `never` when every path transfers.

**Boundary:** Blocks in statement position, including the arm blocks of a match used as a
statement and the branches of a statement `if`, do not yield values; a non-unit last expression
there is an ignored result under STMT-001. A borrow of a block local cannot leave the block, since
the local ends at the closing brace.

**Diagnostics:** A yielded value that does not match the expected type reports the ordinary
mismatch for that position. A value left at the end of an arm block of a statement match, or of
a branch block of a statement `if`, reports `SEM0087` and suggests using the match or `if` as a
value or dropping the value. A yielded borrow of a
block local reports `OWN0019` at the use of the borrow.

**Evidence:** value block checking in the semantic pass, block value lowering in MIR, native corpus
program [`control-flow-values`](../corpus/native/control-flow-values/imports/flow/if_expression_values.silk).

### LOOP-001 — `while` is a boolean pre-test loop

**Status:** Confirmed

`while condition { body }` evaluates `condition` before every possible iteration. It enters the body
only when the result is `true`. A false initial result executes the body zero times.

```silk
fn countToThree() -> i32 {
  let mut count = 0
  while count < 3 {
    count = count + 1
  }
  return count
}
```

The condition is evaluated four times, the body three times, and the result is `3`. Body fallthrough
or `continue` begins the next condition evaluation; `break` continues after the loop.

**Boundary:** The condition must be `bool`; there is no integer or optional-value truthiness. A
loop that repeats while a value matches a pattern is the pattern loop `while let Pattern = expression
{ body }` (see [PATT-022](patterns-and-destructuring.md#patt-022--while-let-repeats-while-one-refutable-pattern-matches)).
The bootstrap language has no `for`, unconditional `loop`, labeled loop, or value-producing `break`.
Equivalent iteration is expressed with `while` and explicit mutable state.

Every path that repeats must restore a compatible ownership state for outer bindings. Iteration
locals are new lexical owners on each iteration and clean before the next one begins.

**Diagnostics:** A non-boolean condition reports `SEM0011`. A repeating path with incompatible owner
liveness reports `OWN0005` and identifies the loop and affected owner. Other invalid reads, writes,
moves, and borrows receive their ordinary diagnostics.

**Evidence:** mutable loop specification,
[loop ownership](ownership-and-borrowing.md#loop-001--every-repeating-path-must-restore-a-compatible-ownership-state),
mutable-loop tests.

### TRANSFER-001 — `break` and `continue` target the innermost loop

**Status:** Confirmed

`continue` ends the current iteration and begins the innermost loop's next condition evaluation.
`break` exits the innermost loop and continues with the following statement. Neither form carries a
value. The loop body establishes this transfer target; its condition is evaluated in the
surrounding transfer context. A match arm inside a condition can return from the enclosing
computation or transfer to an already enclosing loop, but cannot target the loop whose condition
is still being evaluated.

```silk
fn stopAtThree() -> i32 {
  let mut index = 0
  while true {
    if index == 3 {
      break
    }
    index = index + 1
    continue
  }
  return index
}
```

Every live owner created inside an exited arm or iteration is cleaned before the transfer reaches
its target. The transfer does not bypass borrow ending or structured cleanup.

**Boundary:** `break` and `continue` are invalid outside a loop. Bootstrap has no labels for
targeting an outer loop directly and no `break expression` form. `return` exits the function or
Effect body rather than merely exiting a loop.

**Diagnostics:** A loop transfer outside any loop reports `SEM0038`. Supplying a value or label
receives a parser diagnostic. Ownership and cleanup conflicts at a transfer use their ordinary
`OWN` diagnostics.

**Evidence:** mutable loop specification,
loop cleanup specification,
mutable-loop tests.

## Exhaustive matching

### MATCH-001 — A match states how it accesses its scrutinee

**Status:** Confirmed

A match evaluates its scrutinee exactly once. `match value` is available only when the scrutinee is
Copy. `match move value` consumes one complete owner. `match &value` borrows it shared, and
`match &mut value` borrows one mutable place exclusively. `match place value` inspects the tag of
an owned place and introduces arm-local projection proof without consuming or borrowing the whole
payload. Its explicit field moves occur only after a guard succeeds.

```silk
struct Token { kind: i32 }
struct End {}

fn inspect(event: Token | End) -> i32 {
  return match &event {
    Token { kind } => kind
    End {} => 0
  }
}
```

The shared match leaves `event` owned by the function. Pattern bindings inherit the selected access
mode; a consuming match transfers complete selected payload ownership into its arm.

**Boundary:** A bare affine match is invalid because it would hide whether the operation copies,
borrows, or consumes. A shared or exclusive pattern place cannot escape its arm; a copied stored shared view keeps its
own declared data lifetime. Place refinement cannot leave missing storage through a reference or
an enclosing whole-value user `Drop` hook. An exclusive match requires a mutable place.

**Diagnostics:** A bare affine match reports `OWN0003`. Exclusive access to an immutable root
reports `OWN0007`. An invalid borrowed scrutinee place reports `OWN0009`; escaping a borrowed pattern
binding reports `OWN0006`.

**Evidence:** [match ownership](ownership-and-borrowing.md#match-001--a-match-declares-how-it-accesses-its-scrutinee),
exhaustive matching specification.

### MATCH-002 — Nominal patterns are complete or explicitly omit fields

**Status:** Confirmed

A nominal pattern names one possible nominal member and either names every field exactly once or
uses `..` to acknowledge omitted fields. Fields may bind under their own names, bind under another
local name with `field: local`, or contain a nested nominal pattern.

```silk
struct Span {
  start: i32,
  end: i32,
}

struct Token {
  kind: i32,
  span: Span,
}

fn start(token: Token) -> i32 {
  return match &token {
    Token { span: Span { start: offset, .. }, .. } => offset
  }
}
```

Pattern bindings are flat, arm-local declarations. They do not shadow an existing declaration in
the same visible scope. In a consuming arm, omitted affine fields remain that arm's cleanup
obligations; `..` does not leak or forget them.

**Boundary:** Omitting a field without `..`, naming one field twice, naming a field absent from the
member, or introducing a conflicting binding makes the arm invalid. A whole-member pattern such as
`Token token` binds the complete payload and therefore needs no per-field list or `..`.

**Diagnostics:** A missing field reports `SEM0046` and suggests naming it or using `..`. A duplicate
field reports `SEM0047`; a binding conflict reports `SEM0048`. Unknown members or fields receive
their specific match or field diagnostic while other supplied pattern facts remain available.

**Evidence:** exhaustive matching specification,
matching tests.

### MATCH-003 — Match coverage is exhaustive and guards do not prove coverage

**Status:** Confirmed

Arms are tested in source order. An unguarded member arm covers its member. A guarded arm handles
that member only when its guard evaluates to `true`, so it removes nothing from the remaining
coverage set. `_` covers every remaining member and makes every following arm unreachable.

```silk
struct Token { kind: i32 }
struct End {}

fn classify(event: Token | End) -> i32 {
  return match &event {
    Token { kind } if kind > 0 => kind
    Token { .. } => 0
    End {} => -1
  }
}
```

The second `Token` arm remains necessary because the first arm's guard may be false. Every guard
that completes must have type `bool` and may inspect its provisional pattern bindings without consuming them.
A guard that transfers control exits the enclosing function, Effect, or loop; it does not try another
arm. An all-transferring guard has type `never` and needs no Boolean result.

A scalar enum begins with its complete declared member set. An unguarded qualified member pattern
such as `Status.Ready` covers that exact canonical member; a guarded occurrence does not remove it.
Enum patterns bind no payload, and `_` covers every remaining member just as it does for a
structural union.

A nominal union begins with one coverage leaf for each variant of its complete applied parent.
`Option<i32>.Some { value }` covers only `Option<i32>.Some`; a guarded occurrence removes nothing.
When the parent is itself a structural-union member, coverage retains the outer member and inner
variant path rather than flattening either identity.

An integer, `char` or `bool` scrutinee begins with every value its type holds. Unguarded literal,
range and alternative arms remove the values they select, so arms that select every value need no
`_` ([PATT-025](patterns-and-destructuring.md#patt-025--covering-every-scalar-value-makes-a-match-exhaustive)).

**Boundary:** A match missing any member is invalid. A duplicate unguarded member, an arm after `_`,
or another arm made impossible by earlier coverage is unreachable. A guarded arm alone never makes
a member exhaustive.

**Diagnostics:** An incomplete structural-union match reports `SEM0044` and lists the uncovered
members or nominal variant paths. An unreachable arm reports `SEM0043`. Scalar enums use the more
specific coverage codes:
`SEM0158` for missing members, `SEM0159` for a duplicate unguarded member, and `SEM0160` for an arm
after `_`. A non-boolean guard reports `SEM0045`. A guard that moves, drops or assigns a place
declared outside it, a provisional binding included, reports `OWN0008` because later arms may
still need the unchanged payload and owners.

**Evidence:** exhaustive matching specification,
coverage tests.

### MATCH-004 — Matching narrows only inside the selected arm

**Status:** Confirmed

Inside a member arm, bindings and projections use that precise member type. The original
scrutinee's declared union type does not change outside the arm. A borrowed match may therefore
inspect a narrowed member and later continue using the unchanged union owner.

```silk
struct Token { kind: i32 }
struct End {}

fn inspect(event: Token | End) -> i32 {
  let result = match &event {
    Token { kind } => kind
    End {} => 0
  }
  return result
}
```

Within the first arm, `kind` comes from a precise `Token`. Outside the match, `event` remains
`Token | End`.

A scalar enum member pattern selects one value but introduces no member subtype or backing-integer
narrowing. The scrutinee and every use of it remain the enum's nominal type inside and outside the
arm.

A nominal-union variant pattern narrows only the selected arm to its active payload fields. It does
not create a variant subtype: the complete applied parent remains the value type transported into
and out of the match.

**Boundary:** Match narrowing does not introduce general subtyping, mutate a binding's declared
type, expose a union's numeric runtime tag, or carry a borrowed member binding outside its arm.

**Diagnostics:** A structural pattern member absent from the scrutinee reports `SEM0042`. A scalar
enum pattern from another enum reports `SEM0161`; an integer literal pattern against an enum reports
`SEM0162`. An unknown nominal variant reports `SEM0167`, and a qualifier that is not a nominal union
reports `SEM0168`. Using a member-only field without branch proof receives the ordinary field/type
diagnostic. Escaping a borrowed narrowed binding reports `OWN0006`.

**Evidence:** exhaustive matching specification,
matching tests.

### MATCH-005 — A match joins the results of reachable arms

**Status:** Confirmed

The type of a match expression is computed from reachable arm results. Equal types remain that
type. Views that differ only in their outer region join into one view: arms of `&'a T` and `&'b T`
form `&'r T`, where `'a` and `'b` both outlive `'r`, so both loans stay live while the result is
used. Distinct source-declared nominal value types form one normalized structural union. An arm of
type `never` contributes no result member. Separate occurrence-generated anonymous tuple or record
types do not implicitly join; they require an independently known named aggregate expectation that
is supplied to every arm before analysis.

```silk
struct Left { value: i32 }
struct Right { value: i32 }

fn preserve(input: Left | Right) -> Left | Right {
  return match move input {
    Left left => move left
    Right right => move right
  }
}
```

The result is the normalized union `Left | Right`, independent of arm order.

Immediately after `=>`, braces introduce a block. Its statements execute in source order with the
pattern bindings in scope. When the match is used as a value, the block is a value block under
BLOCK-001 and produces its last expression. Otherwise reaching its closing brace produces `()`. A
block whose paths all transfer has type `never`.
A conditional return with a path to the closing brace still produces `()` on that path, and a
`break` targeting a loop inside the block does not make the block non-completing.

```silk
struct Ready { value: i32 }
struct Waiting {}

fn inspect(event: Ready | Waiting) -> i32 {
  match &event {
    Ready { value } => {
      let answer = value + 1
      return answer
    }
    Waiting {} => {}
  }
  return 0
}
```

`return` exits `inspect`, while the empty `Waiting` arm continues to `return 0`. A block creates a
lexical scope, not a callable or Effect invocation. `break` and `continue` target the nearest
lexically enclosing loop, and `fail` uses the enclosing Effect contract. These rules also apply when
the match appears inside an argument, initializer, assignment, guard, or return operand. A transfer
skips the surrounding expression's remaining operands and operations. Live arm owners and abandoned
earlier temporaries are cleaned once in reverse acquisition order before the enclosing exit.

A `()` block arm joins another `()` arm; a `never` arm contributes no value to a scalar join.
If every reachable path transfers, the entire match has type `never`. A completing block and an
`i32` arm do not form a legal join and report `SEM0049` on the match. In a match used as a value,
`{ 42 }` produces `42`. In a match used as a statement it reports the unused-value diagnostic
`SEM0087`, and `{ drop 42 }` completes with `()`. Braces in other expression positions do not
introduce block expressions.

**Boundary:** Result joining does not convert any arm result or erase its ownership and lifetime
properties. If a result type is unavailable or cannot legally be stored in the resulting union, the
match result is unavailable. Same-shaped anonymous aggregate occurrences are distinct nominal
types, not candidates for structural-union synthesis.

**Diagnostics:** An invalid reachable result union reports `SEM0049` and lists the contributing
types and the precise unavailable member. An unreachable arm contributes neither a result type nor
a second result mismatch. Ownership transfers from result expressions remain governed by their
arm's access mode.

PATT-015–019 define exact whole-value bindings for non-nominal union members; nominal patterns keep
the rules in MATCH-002 and all forms share the contextual rules in
[patterns and destructuring](patterns-and-destructuring.md).

**Evidence:** exhaustive matching specification,
match result tests.
