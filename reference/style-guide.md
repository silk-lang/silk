# Language style guide

This guide records naming, API-shape, and source-usage conventions for readable Silk APIs. Its
rules do not change whether a program is valid. Doc comments follow the
[doc comment style guide](documentation-style-guide.md).

## STYLE-001 — Nominal error types use the `Error` suffix

**Status:** Confirmed

A nominal type designed primarily to be carried through an Effect failure channel should end in
`Error`. The convention is especially important in public APIs, where the name must communicate its
role without requiring callers to inspect the implementation.

```silk
pub struct NotFoundError { id: i32 }
pub struct PermissionDeniedError { id: i32 }

pub effect fn read(id: i32) -> string ! NotFoundError | PermissionDeniedError {
  fail NotFoundError { id: id }
}
```

Use the condition or domain name first and `Error` last: `NotFoundError`, not `ErrorNotFound`.
Module qualification already groups related names, while the suffix lets the type read naturally:

```text
filesystem.NotFoundError
filesystem.PermissionDeniedError
```

Use `Failure` for an unsuccessful outcome variant that carries an error, not for the error payload
type itself. For example, `NotFoundError` names a value while
`Result<A, NotFoundError>.Failure` selects an outcome containing that value.

**Boundary:** The suffix communicates API intent only. `NotFoundError` remains an ordinary value
type and may be stored, passed, returned, or inspected outside an Effect. Conversely, every valid
ordinary type—including `string` and `i32`—may be used as a failure type without an `Error` suffix.

A nominal type that primarily represents ordinary domain data does not gain the suffix merely
because one API may fail with it. Name the type for its dominant meaning.

**Current standard library:** Mostly consistent, as `FileError`, `ParseError`, and
`OutOfMemoryError` show; `SchemaErrors`, `UnknownProperty`, and `DestinationFailure` are failure
payloads that still lack the suffix. `Result<A, F>.Failure` and the fiber `Cancelled` outcome keep
their names because they are outcome variants, not error payload types.

**Evidence:** [ordinary failure values](typed-failures.md#fail-001--any-concrete-lifetime-valid-value-may-be-a-typed-failure).

## STYLE-002 — Operations intrinsic to one type are inherent members with the receiver first

**Status:** Confirmed

An operation intrinsic to one nominal type is declared in that type's inherent `impl` block, with
the value it operates on as the first parameter. Callers qualify the operation through the owner
type:

```silk
pub struct Counter { value: i32 }

impl Counter {
  pub fn increment(self: Self, amount: i32) -> Counter {
    return Counter { value: self.value + amount }
  }
}

pub fn main() -> i32 {
  let direct = Counter.increment(Counter { value: 40 }, 1)
  let piped = Counter { value: 40 } |> Counter.increment(1)
  let method = Counter { value: 40 }.increment(1)
  return direct.value + piped.value + method.value - 81
}
```

The direct, pipeline, and method forms share one contract. `Counter.increment` is an ordinary function whose
parameter zero is the receiver, so supplying a non-empty trailing suffix of its arguments creates a
callable waiting for that receiver. This is not special treatment for Effect APIs: `Effect.provide`
is an inherent member of the `Effect` struct and has the same shape:

```silk
import silk.core.effect { Effect }

let specialized = Effect.provide(computation, &clock)
let piped = computation |> Effect.provide(&clock)
```

An operation that relates several peer types, or that expresses a module-level concept rather than
one type, stays a free function at the module root and is imported or namespace-qualified:

```silk
pub struct Meters { value: i32 }
pub struct Seconds { value: i32 }

pub fn speed(distance: &Meters, elapsed: &Seconds) -> i32 {
  return distance.value / elapsed.value
}

pub fn main() -> i32 {
  return speed(&Meters { value: 84 }, &Seconds { value: 2 })
}
```

Put an operation where its receiver is. A function whose first parameter is the owner and whose
meaning belongs to that type is a member; a function that would pick one owner arbitrarily among
equals is free. The standard library follows this split.

Nominal data types remain primarily data. An inherent `impl` collects the operations intrinsic to
its owner; a conformance `impl Contract for Type` exists because the type conforms to an interface
or service, not to collect functions. When a contract operation is also a useful concrete API,
declare it as an inherent member and map the conformance operation to it; an inline conformance
body remains valid when no separately callable operation is useful.

Another module adds behavior for an existing public type as a free function, never as a member:
inherent impls stay in the type's module, and conformances in the modules
[IMPL-004](generics-interfaces-and-specialization.md#impl-004--an-interface-or-its-nominal-provider-may-own-a-conformance)
permits.

**Boundary:** This is an API convention, not a validity rule. A member may place another argument
first when its domain meaning calls for that order, and a valid inline conformance is not rejected
for lacking a mapped member.

**Evidence:** inherent member index,
callable pipeline specification,
[nominal qualifiers](modules-names-and-visibility.md#name-005--a-nominal-qualifier-exposes-only-its-associated-items).

## STYLE-003 — Examples import the owner type and qualify operations through it

**Status:** Confirmed

Documentation, tutorials, and public API examples import the type that owns an operation and
qualify the operation through that name:

```silk
import model.User { User }

let user = User.make(42)
let reassigned = User.withId(move user, 43)
```

This keeps the operation's owner visible where it is used. A reader identifies `make` and `withId`
as members of `User` without searching the import list or relying on a globally distinct function
name, and the spelling matches the receiver-first convention in STYLE-002. A selected type binding
exposes exactly the type's associated items—variants, contract operations, and inherent members—so
one import names both the type and its operations:

```silk
import silk.core.effect { Effect }

let provided = computation |> Effect.provide(&clock)
return run provided
```

Import a module namespace when the module itself is the subject being taught, or when the operation
is a root declaration with no owner type, as in the primitive namespaces `silk.num.i32` and
`silk.num.usize`. A namespace binding exposes only root declarations and never reaches an inherent
member, so `import silk.core.option` followed by `option.map(...)` is not a
substitute for the owner import. Select a root declaration directly when an example reads it
unqualified or when repeated qualification would obscure the example's actual point; an inherent
member cannot be selected on its own.

```silk
import model.User { User }

fn id(user: &User) -> i32 {
  return user.id
}
```

Use canonical names without aliases in every example, including inline snippets and comments.
Standard-library operation modules provide a public owner,
using a zero-data scope struct when there is no principal data type. Import that owner selectively,
for example `import silk.core.static_sequence { StaticSequence }` or `import silk.mem.pointer { Pointer }`.
Primitive modules keep their lowercase names: `import silk.num.usize` makes `usize.ZERO` available.

Use an alias only to resolve a real name collision. First consider giving the declarations more
specific canonical names. When both names must remain, alias one selected type and keep its
operations qualified:

```silk
import model.User { User }
import audit.User { User as UserAudit }

let user = User.make(42)
UserAudit.record(&user)
```

**Boundary:** This is a documentation and API-style preference, not a compiler restriction.
Namespace imports, member aliases, and hybrid imports have their ordinary language meaning, and a
reference page documenting those forms shows them directly. Select a root type declared beside an
owner, such as `ParseError` beside `Format`, directly.

**Evidence:** [nominal qualifiers](modules-names-and-visibility.md#name-005--a-nominal-qualifier-exposes-only-its-associated-items),
[namespace imports](modules-names-and-visibility.md#import-001--a-namespace-import-binds-the-targets-final-path-segment),
[receiver-first members](#style-002--operations-intrinsic-to-one-type-are-inherent-members-with-the-receiver-first).
