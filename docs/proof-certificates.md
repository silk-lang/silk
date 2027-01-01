# Checking SAT refutations

When `Sat.solve` answers `Unsat`, a second implementation has checked that no assignment satisfies the given clauses together with the query assumptions. This applies to the SAT calls for both exact and approximate circuits. A failed check gives `Unknown` and disables further answers from that solver until reset. Allocation errors propagate to the caller.

This guarantee starts at the clauses supplied to `Sat.addClause`. It relies on the checker, the supplied formula and assumptions, and their correct execution. It leaves the translation from Silk to clauses, including symbolic execution, rewriting and bit blasting, in the trusted code. Some questions are answered entirely by those earlier stages. A contract marked `proved` can therefore have zero SAT certificates. See [what a proof takes for granted](verification.md#what-a-proof-takes-for-granted).

## Checking the generated contract before parsing

[Contract weaving](../compiler/src/lang/contract_weave.silk) inserts
a function that checks the clauses surrounding a call, and moves the
clauses of a loop in front of its condition. Whenever Silk weaves a unit for verification it also reads back the generated tokens.
This happens before parsing and does not require `--check-solver`.

For every generated `verifyRequires`, `verifyEnsures`, `verifyInvariant`
or `verifyDecreases` marker the checker looks up its original clause
by byte offset. The clause must exist, have the right kind and be unused.
At the end every recognized clause must have been used. These two checks give a one-to-one
correspondence even when an implementation moves contract definitions
to the end of a block. A second marker used for compile-time evaluation
of a constant function, `verifyKept`, is outside this count.

The checker compares token kinds, identifiers, byte offsets and lengths
in the clause expression. It matches an `old` reference to the next
capture, checks the name and compares the entire captured argument.
For a pattern clause it checks the match on the result, the original
pattern, dereferences of bound values and the fallback arm. A mismatch
produces a diagnostic at the clause and prevents verification.

The header of a loop is read back around its clauses. The original
condition must follow them, joined by `&&`, with the rest of the header
and the start of the body unchanged. For a `while let` the pattern must
move into an `if let` whose `else` leaves the loop. If the header contains
a closure with clauses of its own, only the clauses are compared.

This check starts at the scanner's list of clauses. It still
relies on the lexer, the scanner, source offsets, recognition of payload
names and `old` calls, binding and typing, and the parser and lowering
passes. It does not establish that the correct function gets called
with the right arguments.

## Checking typed clauses after SSA lowering

When verification lowers a contract function, [the clause
checker](../compiler/src/lang/verify/clauses.silk) reads its body tokens
or, for a generic instance, the template tokens. It compares the kind,
line and column of each generated marker with the corresponding typed
`verifyRequires` or `verifyEnsures` expression in order. It expands
a top-level `&&` from left to right. Each leaf needs a marker with
the leaf's source location. An unsplit clause uses the call's location.

After SSA legalization the loader reads live marker instructions in
allocation order. Each must have the expected kind and location, one
valid operand, no result and exactly one reference from a block list.
Missing, duplicated or extra markers stop verification, even without
`--check-solver`.

For a split conjunction, the first marker takes a zero-extended flag.
Call that flag the prefix. Each subsequent side must branch on the
previous prefix. The false edge supplies `(true, false)` to the join.
The true edge enters the block that evaluates the side, and that block
must dominate the jump supplying `(flag, flag)` to the join. There are
exactly two predecessors. The first parameter, zero-extended in the
marker block, is the obligation. The second is the next prefix.

For prefix `P` and current side `C`, the two parameters therefore mean
`!P || C` and `P && C`. Inductively, the prefix contains precisely the
conjunction of all flags so far. This handles short-circuiting even when
a skipped expression would have no defined value.

For Boolean literals the checker compares the typed value with the
marker input, allowing conversion to a flag by comparison with zero.
For direct integer comparisons through 128 bits it follows zero
extensions and truncations back to the comparison. It checks the
predicate and both operand widths against the typed operands and the
selected target. Two operands narrower than 32 bits promote to signed
32-bit integers unless both are bit-precise. Otherwise the wider
operand determines signedness. For equal widths, an ordered comparison
is signed only if both are signed. The checker expects the smallest
enclosing register of 8, 16, 32, 64 or 128 bits.

For comparisons in registers up to 64 bits, the checker also matches
direct nonnegative integer and Boolean literals with their respective
operands. It walks backwards through integer conversions. Each register
must hold the same number. A sign extension must start with a zero sign
bit. For a left shift by `k` followed by a right shift by `k`, the high
`k` bits of the literal must be zero. An arithmetic right shift also
requires a zero next bit. Under those conditions the pair preserves the
number. Each step goes to an earlier SSA value and the walk must end
at the expected constant.

For a direct unary minus of an integer literal with an ordinary signed
type through 64 bits and a negative typed value, the checker takes the
magnitude from that typed value. It must be between one and the magnitude
of the minimum value of the type. The SSA operation must subtract this
magnitude from zero in the declared width. Two's complement subtraction
also gives the correct bit pattern for the minimum, whose magnitude
uses the high bit. A wider comparison must sign-extend the result.
This check relies on the typed constant evaluator and the declared type.

For a non-effect function whose parameters are integers up to 64 bits,
including bit-precise integers, the wrapper must have one SSA argument
per parameter.
The first live direct call of the wrapped symbol in instruction order
must dominate every normal return. Each reachable precondition must
precede it and each reachable postcondition must follow it, including
the order within a block. After any hidden return address, the call
must pass each incoming argument in order, either directly or by
loading its uniquely initialized slot. This check runs in both modes.
For a parameterless `const fn` the parser preserves the wrapper's
call of its own function when a runtime call is allowed. Otherwise
constant evaluation can erase the body that needs verification.
The check assumes well-formed SSA and the calling convention metadata.
For every other signature the order of clauses and invocation is
checked in the same way, once the invocation is recognized. The values
passed to it are traced by the executor instead. [Where the parameters
are kept](#checking-where-a-clause-reads-its-parameters) is checked for
all signatures.

For comparisons in registers up to 64 bits the checker traces direct
references to integer parameters and `result` back through a load and
any promotion. The promotion must extend the sign for a signed type
and insert zeros for an unsigned type. The load and the sole direct
store must use the same slot address, zero offset and matching types.
The store must precede the load on every path. For a parameter the
stored value must be the SSA argument at its declared position. For
`result` the slot must carry the result marker and the stored value
must come from a call to the function named by the wrapper.

For the same signatures, direct Boolean parameters and results occupy
one byte. Their promotion for a comparison must zero-extend that byte.
A direct Boolean clause passes the load itself to its marker. As a
side of a conjunction it tests the byte for inequality with zero.
For a single logical negation the checker requires that test followed
by exclusive OR with one in a one-bit register. This flips precisely
the truth of the test. If passed to the marker as a byte, the negated
flag must be zero-extended. In all these cases the load must trace
back to the declared parameter or wrapped result as above.

A bit-precise integer of width `n` occupies the smallest enclosing
register of width `w`. If `n < w`, the checker requires a left shift
by `w - n` followed by a right shift by exactly that amount. Each
operation must stay in the same register type. This preserves the low
`n` bits and makes the upper bits copies of the sign bit for an
arithmetic right shift or zeros for a logical one. The declared
signedness determines which operation is required. Repeating the
pair preserves every bit of the first result.

The checker follows the two pairs used when forwarding a parameter
or storing the result, one on reading and one on conversion. In a
comparison, a direct reference first takes the representation of its
declared type. Widening to a larger register extends according to
that type. If the common comparison type occupies only part of the
register, both converted values must have the corresponding final
shift pair. This includes a comparison between an ordinary integer
and a wider bit-precise integer. A full-width type requires no shifts.
These checks establish the low bits and their extension independently
of the symbolic executor's interpretation of the shifts.

The binding check relies on typed name resolution, well-formed SSA,
the target data model and the memory rules for indirect writes. It does not distinguish two calls
to the same function by name alone. Named constants, computed operands,
negation of bit-precise operands and comparisons in 128-bit registers lack
a general check of their values.

For unconditional clauses the checker also uses the control flow graph.
On every path from entry to a reachable return, the marker must occur
before that return. Successive unconditional markers must occur in
order, including within a block. Two exceptions matter.

* A pattern postcondition applies only to the matching result. The
  checker finds the generated `=>` and the typed match whose first
  arm contains this marker. The second arm must be a wildcard.
  For both generic and ordinary functions the checker reads the
  variant name and any tuple bindings before the marker.
  The guard must cover every normal return. Its single explicit
  label must agree with both the typed case and the value of that
  name in the enum declaration. The default enters a different arm.
  For a 128-bit load, a case outside the switch range requires
  equality with both halves of the constant. Otherwise the switch
  on the low half must be entered only when extending those bits
  reproduces the original load, using the declared signedness.
  The failed comparison must go to the switch default.
  Only the guard may enter the selected arm. That arm must dominate
  the marker, and every return or edge leaving its region must first
  pass the marker. This includes each side of a split conjunction.
  The guard must use a load at offset zero from the address recorded
  for `result`, with the expected width and extension. For a tagged
  enum a marker on that load can list the values of the tag, and then
  they must be exactly those of the declaration. For a plain enum no
  such list is justified.

  For a tuple pattern each named field must match the typed
  binding at that position, counting every omitted field marked
  with `_`. The checker takes the field type from the declaration
  and obtains its offset from the target layout. Each bound field
  needs a slot initialized from that offset on the same result
  address used for the tag. Direct comparisons of ordinary integer
  fields in registers up to 64 bits must read through the correct
  stored address. This includes comparisons in effect functions.
  The check relies on the shared layout routines, typed resolution
  of the operand and the assumptions about indirect writes above.
  A clause that computes with a field must still read the right names,
  [as described below](#checking-where-a-clause-reads-its-parameters).
* An effect operation can fail or be interrupted. An ordinary
  postcondition can be absent on returns confined to the nonzero arm
  of a test against zero, when the zero arm leads to the marker.
  Preconditions must still precede all returns. The condition must
  compare the first byte of the wrapped call's result with zero.
  The checker reads backwards from the branch through the comparison
  and the byte load. For a register result the store at offset zero
  must write the primary result of that call. Later stores for the
  same slot may write higher offsets. For an indirect result the call
  must take that slot as its first argument with the hidden return
  address attribute. Unrecognized intervening operations prevent this
  exception to the ordinary return rule.

This relies on the body and template ranges, source locations, the
compiler's dominator analysis and the calling convention. It assumes
the first byte encodes the effect tag, with zero for success. It does
not prove that the enum declaration itself was typed correctly,
that the callee emits the right tag, that the address recorded for
a compound result is correct, or that payload bindings and marker
operands compute the original expressions. A path that never reaches a return still
needs separate termination and safety checks. Loop clauses have
[a check of their own](#checking-loop-clauses).

### Checking where a clause reads its parameters

A clause means what it says only if `x` in it is the parameter `x`.
[`homes.silk`](../compiler/src/lang/verify/homes.silk) checks this in
three steps for every wrapper, whatever the types of its parameters.
A mismatch stops verification in both modes.

1. **Each parameter has one home.** The declared parameters are visited
   in order. Each needs a stack slot with a single address, or the copy
   that the caller made for it. The incoming words must fill that slot
   in order, without overlap and inside the size of the type. The type
   markers on the slot must carry the name of the parameter. All
   incoming words must be used, and nothing may write directly to a
   home after its markers. `result` and the `old` values get their homes
   from their own markers. The names bound by a pattern get theirs from
   the slots at the start of the selected arm.
2. **A compared place is read exactly.** For an operand such as `x`,
   `*p`, `s.len` or `self.a.b` the checker derives the home, the field
   offsets and the references to follow. It takes these from the typed
   expression and the target layout. The SSA value must come from
   precisely those loads. In a postcondition each of them must come after
   the invocation.
3. **Other clauses read the names they contain.** The expression and
   the code between two markers must use the same set of locals. They
   must load scalar locals in the same order, and the fields named in
   the expression must be read in that order too. This covers calls,
   arithmetic, indexing and conditional expressions. The initializers of
   `old` values are checked in the same way.

The compiled code reads an integer of more than 128 bits in pieces. For
one of these the steps check which locals and addresses are used, but not
the order in which the values are read.

The third step does not establish what the code computes with the values.
That is [the next check](#checking-what-a-clause-computes). The third
step skips an expression with a part that it does not follow, such as a
nested `match`, a closure, a condition known in advance or a local in
a constant expression. The steps also rely on typed name resolution, the
layout routines and the absence of indirect writes to a home.

### Checking what a clause computes

[`values.silk`](../compiler/src/lang/verify/values.silk) follows the
typed expression of a clause and the SSA value of its marker together,
down to places and constants. This also covers patterns and the
initializers of `old` values that are numbers. A mismatch
stops verification in both modes.

- **Operators.** Each needs its own SSA operation with both operands in
  their positions. Its width and signedness follow from the types of the
  operands by the rule for comparisons above. A shift takes both from its
  left operand. Division, remainder, right shift and ordered
  comparisons must be signed or unsigned accordingly.
- **Conversions.** A wider register needs the extension that the sign of
  the source type asks for, and a narrower one a truncation. A
  bit-precise result must be cut to its width with a pair of shifts.
- **Floats.** Next to a NaN only `!=` is true, so a comparison needs the
  matching ordered predicate, or the unordered one for `!=`. A conversion
  to or from an integer must have the sign of the integer type. One to a
  bit-precise type must first be limited to its range.
- **`&&`, `||` and `?:`.** The left side must decide the branch. The path
  that skips the right side must bring zero for `&&` and one for `||`.
  Each arm of `?:` must bring its own value.
- **Constants.** A constant must equal the value in the typed tree.
- **Places.** They are read as in the second step above. An element
  must be at its index times the size of its type behind the start of its
  own array, slice or pointer. Fields of elements, `*p` and names
  that a pattern binds are followed in the same way.
- **Ranges.** The start and the length of `s[a..b]` must come from `s` and
  its own bounds, each limited to what is there.
- **`match`.** The switch must test the tag or number of its own value,
  each case must lead to its own arm, and each arm must bring its value.
- **Pointers and text.** The comparison of two pointers or two `str` must
  use both operands and have the right result for equal and different
  ones. The characters of a short literal are compared with the source.
- **Calls.** A direct call must name the declared function, method or
  instance. Each integer argument is followed in its position, with the
  conversion to the type of the parameter. So is a float. References and
  structures that are places must come from exactly those places. A
  structure can be passed by its address, by the address of its only
  copy, or by its words in order. The check therefore notices that two
  structures changed places.

An expression that the walk does not know is accepted, and the rest of
the clause is still checked. This applies to builtins, closures, `unsafe`
and other blocks, calls through a pointer, bit fields of C, `match` and
`?:` with a result that is no number, and `match` on a number with an
exact width or more than 64 bits. An index wider than a pointer is not
compared, nor how the loop that compares two `str` counts. Calls with
a result wider than 64 bits are not followed. If an argument is a wider
integer, or a structure that is no place, the arguments behind it are
checked only from the back up to the next one of that kind. The
walk also gives up after 100,000 steps in one clause. It relies on the
types and constants in the typed tree. It does not know the names of
functions with an assembler label.

### Checking the facts attached to a type

A proof takes for granted that an incoming value is one of its declared
type. The name of its marker lists these facts, such as the range of an
integer, the tags of the variants of an enum, the size of what a reference
leads to and whether it is exclusive. A wrong entry would be an unfounded
assumption. [`types.silk`](../compiler/src/lang/verify/types.silk) reads
the list with the parser that the executor uses and walks the declared
type beside it.

Every entry must have the kind, offset, size, sign and flags that the
type calls for, under the same variants, and none may be missing or left
over. An entry for opaque bytes can stand for any part of the same size,
as it states no value. It must say so if the part can hold an address.
An `old` value must carry no facts. The list for `result` in the body of
a function decides whether a caller has to follow a callback that it
returns. This is compared with the return type, and must be there if the
type can hold an address. So is what a method notes about its `self`.

The tags of an enum with payloads are a list of numbers and ranges, such
as `t3/2=9.300.65533` for 9, 300 and -3 in two bytes. Without a list they
count up from zero. The check takes the tags from the declaration, cuts
them to the size of the tag and asks that the list has each of them once
and no other. The entries of a payload must name the tag of their own
variant. If two variants have the same number, no list is accepted and
the value has to be opaque, since the tag does not say then what it
holds. In a function, a `match` or `Type.isVariant` notes the same list
about the tag it reads. It must be that of an enum which the function
matches on or tests. The check does not see which of these reads it
belongs to.

The check shares the type table, the layout routines and the record flags
for slices, closures and interfaces with the lowering.

### Checking the markers inside a body

The lowering also leaves markers at reads, calls, indexes and casts. Some
state a fact that a proof takes for granted, such as the width of a number
that was just read. Others ask for something, such as an index that is in
bounds. If one of these is missing, nothing is asked. So a wrong marker
and a missing one can both prove a false contract.

In a verify build the lowering records which instructions each typed
expression became, and the value or the address that it has. It does the
same for calls, initializers, variables without a value and the functions
of effects. [`sites.silk`](../compiler/src/lang/verify/sites.silk)
compares the markers with these records before anything is proved. The
innermost record around a marker says what it belongs to.

| Marker | Must hold |
| --- | --- |
| `unsigned`, `signed`, `points`, `raw`, and the flag for a `bool` | The expression with this value, the result type of the call, or the object it was read from has this width and sign, a reference to at least as many bytes, a raw pointer or a `bool` |
| `bounds`, `range`, `unsized` | Each index and each range, except into a raw pointer, has one. The index and the bounds are the values of their expressions. The length comes from the array type or from the same slice, and so do the address and the size of an element |
| `made`, `slice` | Each slice that is written as a pointer and a length, and each read of the pointer in one, has it, with both words and the size of an element |
| `unset` | Each array in a variable without a value has one for all of its bytes, if some bytes are no value of its elements |
| `recast`, `callable` | Each cast of a reference to another type, each `@bitcast` to a struct that not all bytes are a value of, and each closure made of a function pointer has one with its value |
| `passes` | The parameters of the called type, each in its place and with the facts of its type, and the value that the call passes. The object or the captures come first |
| `plain` | The result type of the next call holds no address |
| `gone` | The expression has the type `never`, and nothing follows in the block |
| `tag` | The tag was read from the enum that the `match` or the test is about |
| `forward` | The function starts a lazy call of an `effect fn`. Each such function has it |
| `self` in a method | The first thing in the slot of `self` |

A missing marker of the first kind, a missing `passes`, `plain`, `gone` or
`tag` only loses proofs, so it is not reported. A marker at a value that
no record knows is accepted. That happens in functions that the compiler
makes for combinators of effects.

The records come from the lowering too. If the record of an expression is
missing, nothing notices. Whether the instructions compute what the
expression says is not compared here.

### Checking loop clauses

A wrong operand in the marker of an `invariant` or a `decreases` cannot
give a false `ensures`. The executor asks for each clause with the same
instructions that it later assumes. A loop without a measure is reported
as `partial`. Two other mistakes matter. A loop goes on only while its
markers count as true, so a wrong value would hide its body. And a clause
that is lost or reads another variable counts as shown although nobody
showed it.

[`loops.silk`](../compiler/src/lang/verify/loops.silk) compares the typed
clauses of every body with the markers of all functions lowered from it,
including its closures and effects. The clauses of a loop must appear
whole and in order, each with its kind and source position. An `&&` in an
`invariant` counts once for each side. The block of the last marker must
branch on a value that is known to be one. A loop whose clauses are
missing must be absent itself, as code behind a `return` is. The code of
a clause must read the locals and fields that the clause names, in the
same way as [for parameters](#checking-where-a-clause-reads-its-parameters).

A loop whose body always leaves it never goes round again, so the finished
code has no loop there. A marker in front of the clauses therefore says
where they start and how many follow. Everything from there to the last
one is evaluated as a clause: it may not change memory or end the program,
and a call that never returns does not lead out of it. If the loop does not
go round again, its `invariant` has to hold once, when it starts, and its
`decreases` asks for nothing. Clauses are never taken for those of a loop
around them. The comparison with the source covers this marker too: it has
to come first in its block and give the right number.

The lowering no longer states that nothing follows a loop without an exit
in an expression. The proof has to show it.

The sides of an `&&` must be joined as in other contracts, and each
marker is followed back as described in [what a clause
computes](#checking-what-a-clause-computes), with the same limits. This
includes loops in closures, effects and other blocks in expressions. Each
turn of a `static for` has the same clauses with locals of its own. They
must be those of one turn, but the check does not know of which. Names of
captured variables and of others without a place of their own are not
checked. The check does not compare the blocks that the last
branch leads to with the source.

## Checking the original solver question

```sh
silk verify --check-solver --timings --root src src/main.silk
```

For each nontrivial refutation, Silk now builds a fresh circuit from **all** the facts and query terms supplied to the solver, including facts omitted by the search. No learned clauses carry over. This pass skips substitution, whole-word reasoning, case splitting and approximate circuits. An answer counts only after the SAT checker confirms the refutation. An explicit literal `false` among the inputs contradicts the question directly and needs no replay.

A disagreement or incomplete replay prevents a proof, even on speculative queries or dependencies. A disagreement by itself supplies no source counterexample. The command exits with status 3 unless a failure takes precedence. The replay gets a separate allowance under the same `--budget` setting. A larger budget can help when a circuit is expensive. Replay skips both reading and writing cached proofs and reports. It can be combined with `--audit` to check callers and coverage.

The executor supplies the goal followed by the path conditions in
reverse execution order. On replay, Silk traverses this list backwards
so it can build the goal using conditions already established by the
checker. This permutation preserves the conjunction for every assignment.
The facts are still required and a circuit that exceeds its limit gives
`unknown`. The ordering change applies only to original questions.
Reachability still uses the entry and return paths with the facts.
Equivalence checks still run without facts.

The SAT count includes replay work. The separate line for original questions counts successful replays, incomplete checks and disagreements.

With `--timings`, the diagnostic for an incomplete replay includes the
number that could not start. With `--smt-out DIR`, a `; replay` comment
after an original answer records the outcome, the budget available to
that query and the work charged to the shared allowance. A speculative
check gets a smaller allowance. The work includes circuit construction
and propagation, and can exceed the budget because the solver checks
the limit at conflicts. A zero budget means the check never started.
An incomplete circuit or unfinished search still leaves the claim open.

### Checking the integer operations that build the question

A solver question starts **after** term construction. For example, the [widened quotient error](verification-arithmetic.md#widening-a-quotient-and-its-divisor) could turn a false equality into `true` without sending a question to the solver.

With `--check-solver`, the [scalar checker](../compiler/src/lang/verify/scalar_check.silk) also builds reference terms directly from the operands of the integer SSA instructions it sees. It covers binary operations, division guards, ordinary integer comparisons, width changes, selects, overflow results and flags, saturating arithmetic, rotates, bit counts and integer minimum and maximum. It interns the reference nodes without the ordinary arithmetic simplifications. Two identical handles mean the same term. For every other pair the checker forms a raw inequality. For a proof to pass, their disjunction must have a checked refutation on a fresh circuit with **no** execution facts or preconditions. Each goal gets one separate `--budget` for this comparison.

For unsigned multiplication of two `w`-bit values with `w <= 64`,
the reference checks the upper half of the product of the zero-extended
inputs. The mathematical product is at most `(2^w - 1)^2 < 2^(2w)`, so
those bits are nonzero exactly when the result exceeds `2^w - 1`.
The executor instead compares the widened product to the widened
wrapped result. The reference does not use that wrapped result for the
flag. Both sides can share the multiplication circuit. Above 64 bits
the reference uses `y > (2^w - 1) / x`. At zero the bit-vector quotient
is all ones, so this test also correctly returns false.

The integer count includes identical handles. All comparisons in a goal count as unconfirmed if their joint check runs out of work or finds a disagreement. On a disagreement Silk reports `unknown` and withholds any witness derived from that translation. Incomplete checks also prevent proof. A higher budget may help an incomplete check. It cannot resolve conflicting semantics.

The comparison starts with the operands chosen by symbolic execution. Both sides share the term store, bit-vector circuit encoding and SAT checker. It cannot establish that the compiler lowered the right instructions, explored every reachable state, modeled memory and calls correctly, or used valid assumptions. It does not cover floating point, pointer identity shortcuts or the verifier's internal path and memory operations.

### Checking branch joins

When two executions meet, the [path checker](../compiler/src/lang/verify/path.silk)
builds each path predicate by conjoining its stored steps, without using
the rules that simplify or join paths. Let `L` and `R` be the incoming
predicates, `M` the merged predicate and `G` the guard choosing the left
side. Silk checks both equalities for all assignments.

* `(M && G) == L`
* `(M && !G) == R`

Together these require that the merged path covers exactly the two
incoming paths and selects the right side for each input. Checking only
the union would miss an exchanged guard. For differing result lanes and
values live on both sides, Silk compares the merged value with a raw
conditional expression using the same guard.

The same equations apply in reverse to a split, even if the executor
immediately drops one side. For a branch, the reference guard tests the
SSA value against zero. For a switch, each guard compares the value
with one case and passes the remainder to the next case or default.
For a callback choice, it uses the condition of the function selection.

Each block invocation starts a separate cursor in its SSA instruction
list. At dispatch the next instruction still present in that list must
be the one being executed. After any number of accepted dispatches
the cursor therefore identifies exactly the remaining suffix, allowing
only removed instructions to be skipped. A block reaching its exit
must have consumed the whole list. This check covers order, omissions
and repetitions up to the point a path stops.

For a completed SSA jump, return, branch or switch, the checker reads
the successor states actually saved by the executor. It takes the
destination and argument list from the original edge. It checks the
destination, ordered arguments or return values against their SSA
slots, and the saved memory heads against those at the block exit.
An omitted edge contributes the predicate `false`. Any extra successor
fails the check. A state still holding its saved memory at frame exit
must have an impossible path. The verifier checks this before freeing
the frame, even if the state disappeared from the work queue.

Two states may be merged only for the same block and argument count.
On entry to a block the checker compares installed parameter values
and saved live values with the merged state.

Both modes check the return path and all returned words against
the final state, including unused result slots. After writing all
results of a call, the checker reads the caller's SSA slots back in
order. A missing word or a value whose width differs from its SSA
slot leaves verification open. Equal widths require the original
word. For a narrower slot the reference takes the low bits. For a
wider slot it zero-extends the word. Both operations use raw terms.
When an indirect call merges several possible functions, the checker
also compares the installed results with the merged words.

This establishes the transfer of register values given the result
list, SSA slot identities and the width conversion rule. It assumes
that the call signature and the original list describe the source
result. It does not establish the contents of a result copied through
memory or the correctness of the merge itself.

In both modes, for direct and indirect calls the checker compares the list
prepared for dispatch with the SSA operands in order, including the
function pointer of an indirect call. On frame entry it compares the
installed arguments with the supplied values. For arguments copied
by value the contents and the storage have separate checks below.

For each position the comparison accepts identical terms immediately.
A missing term or unequal widths count as a difference. For different
terms of equal width the checker forms a raw inequality. Before reporting
a proof or a failure, it must rule out their disjunction on a fresh
circuit with no path facts or preconditions. Otherwise the result is
`unknown`. This matters even for a counterexample. Running with numbers
can repeat the same error in the order of the arguments.

These comparisons use one separate solver budget per goal. They share
the branch group with the extra comparisons in `--check-solver`.
The checks rely on the SSA operand list, the frame offsets and the
identity of the terms in the caller. They would miss a change to the
source of both sides of the comparison.

A contract's call of its own function or method has an additional check.
The argument counts must agree after excluding any hidden result
address. Both verification modes check the receiver and arguments
passed directly as addresses. A missing value or width mismatch
leaves verification open. Ordinary verification requires the incoming
and outgoing addresses to be the same symbolic term. With
`--check-solver`, the checker compares the full words for equality
without path assumptions. An exclusive reference can have a fresh
base. In both modes the checker looks up the replacement recorded
for that input. It never substitutes a different input merely because
both arguments have the same type.

For an argument passed by value in memory, the incoming and outgoing
addresses can differ. The checker compares the contents immediately
before the contract calls its body. It uses the incoming argument's
ABI size or the size of the local copy identified at the parameter
marker. If both exist the sizes must agree.

When a contract copies an indirect parameter into a local slot, two
comparisons are necessary. Before the first contract instruction the
checker records the incoming address and history for each such copy.
At the parameter marker, before assuming any type facts, the source
must still have that history. The marker must name the base of the
expected new slot of the exact size. The checker compares its bytes
with the recorded input using the rules below. This applies both
when proving a contract and when using it at another call.

Describing the value can replace exclusive references with fresh
addresses. The checker records the slot and its history immediately
after that step. At the call the path must extend the path of the
marker, and the same slot must still be live with that history.
The second comparison starts at this described slot and checks the
bytes forwarded to the body. Checking only this second equality could
accept two copies of the same incorrect value.

This argument assumes the compiler correctly associates source
parameters with incoming argument positions, copies and markers in
SSA. The verifier recognizes a full copy from an argument to a fixed
slot followed by its marker. These comparisons alone do not validate
that mapping or the replacements during description.

Identical addresses describe the same bytes in that state. Otherwise
both ranges must lie at known offsets within live, bounded stack slots
or exclusive regions. The checker reads up to 128 bytes per argument
in groups of eight, with a final shorter group as necessary. The groups
partition the range. Equality of corresponding groups implies equality
of every forwarded byte. Ordinary verification requires identical
symbolic terms. Replay includes each group in the equality checks.
A missing range or a gap encountered on a read leaves the comparison
open. For larger arguments at distinct addresses, the destination
must be the base of a stack slot of exactly the declared size. Its
history must be a single complete copy of the expected input on top
of the initial state of that slot. The source location and its current
history must match the copy record, as described below. This check
applies to a temporary prepared by the wrapper as well as to a
private copy on frame entry.

When the calling convention requires another private copy on frame
entry, the checker records the position, address and memory history
of every by-value argument before copying any of them. It saves the
next region index immediately before each copy. After all arguments
have been installed, each source must still have its original history
and each received argument must name the base of the live stack slot
created at the expected index with the declared size. Two identical
arguments still require separate new slots.

The checker compares up to 128 bytes as above. For larger arguments
the new slot must contain exactly one copy of the source range on top
of the slot's initial history, using the record check below. This
covers both entry into a body and use of a contract. Setting up symbolic
inputs to prove a contract does not perform this extra copy.

When using a contract for a call with a result in memory, the checker
takes the destination from the original call's first argument in SSA,
skipping the function pointer for an indirect call. The call and the
invocation inside the contract must agree that there is a hidden
result address and give the same nonzero size. The invocation must
use the base of a live temporary slot of exactly that size.

The executor gives that slot fresh symbolic contents and copies them
to the caller. The checker saves the source memory history before
copying and requires it to stay unchanged. The regions must be
distinct because the temporary ends with the contract. Up to 128
bytes, both modes check the equality of all groups of bytes without
path assumptions. In particular a postcondition cannot supply the
equality needed to validate its own result copy.

For larger results the checker saves both memory histories and the
exact source and destination ranges before copying. It then reads
the history installed for the caller's region. Its newest record
must be an unconditional copy of the full fixed size, at the expected
offset, on top of the saved destination history. The record must name
the saved source history and source location. Both histories must
predate this record. A conditional update, intervening write or
different range leaves the result open.

Under the semantics of a copy record, for each offset from zero to
the size exclusive, the destination byte is the source byte at that
offset in the saved history. Bytes outside the range come from the
previous destination history. Both ranges were checked to fit their
regions, so the offsets do not wrap. This structural argument relies
on immutable history records, region identity and correct interpretation
of copies by subsequent reads. The record check runs inside Silk and
is separate from external checks of the exported solver questions.

The argument relies on the mapping from a parameter to its storage,
the incoming ABI size and the memory model. In particular the model
must give new regions distinct identities and preserve the meaning of
a saved history. It still matters which values the wrapper supplied
before frame entry.

A floating-point register must preserve its entire bit pattern
from the contract to the body. Both modes use bit-vector equality.
It distinguishes the signs of zero and preserves every NaN payload.
This checks data movement only. It gives no guarantee about rounding,
arithmetic or the comparison of floating-point numbers in the program.

In both modes, each incoming integer register must also match
the corresponding outgoing register. Three details affect this comparison.

* A bit-precise scalar can use only part of its register. For an
  unguarded, standalone integer parameter observed as the same input
  variable, the checker reconstructs the register using its declared
  bit count and signedness. It takes the low bits of that input and
  independently sign-extends or zero-extends them. On every value that
  fits the declared type, this equals the incoming word. No bit count
  is inferred from the forwarded value. A field or guarded variant
  does not justify discarding any bits of the register.
* A reference can travel in an integer register. When the proof gives
  an exclusive reference a fresh base address, it records which input
  word the address replaced. The comparison uses the modeled value
  for that specific word.
* On a little-endian target a small object can occupy only the low
  bytes of the final register. The checker recognizes a store of the
  register at the end of a staging slot followed by a copy from its
  start into an object exactly the size of the copy. The outgoing
  register can equal the original word or that word with the unused
  high bytes cleared. A shorter copy into a larger object does not
  justify ignoring high bits.

For an interface contract the checker keeps the original object in the
contract frame before pairing it with its table. A call through the
interface must pass that object at the first position after any hidden
result address. For a proof of the method, the object can be the fresh
address of that exact input. When using a contract, the object must
equal the caller's argument. The contract receives the pair in one
argument or in two. The implementation takes no table, so a separate
table word is skipped. An ambient default also omits the object.
After these adjustments the counts must agree, and the appropriate
register or memory checks apply to the remaining arguments.

When a caller uses a contract, the executor prepares a second list
of arguments for that contract. The checker goes back to the SSA
operands of the original call. It skips the function pointer of an
indirect call and accounts for each hidden result address using the
call and contract signatures separately. It compares the remaining
operands in order with the values prepared for the contract.

For an interface method the checker compares the receiver with the
original object operand and the extra word with the symbolic table
created for this use. If both are packed into one argument it reads
the words at offsets zero and eight from a live 16-byte slot. The
same read checks a packed receiver when proving a method against a
specific table. The checker still relies on the ABI classification
and on the original object and table belonging together. A symbolic
table does not establish the identity of a concrete implementation.

For a typed conversion to an interface value (`DynPack`), verification
records the source and destination types, the source address, the
returned slot and the instruction interval. After legalization the
slot must be allocated at the beginning of that interval and hold two
pointer words. Evaluation of the source can include nested conversions.
For a concrete pointer or reference the final two stores must write
the source address and the unadjusted table symbol to that slot, in
order and in one block. The checker looks up the expected symbol by
the destination interface's owner and name and the canonical type of
the source object. At least one implementation must match and every
match must agree. For a conversion between interface values the
interface must stay the same, const access cannot become mutable and
the final copy must transfer both words from the source address.

For a dynamic call the parser preserves the method identifier from
the token. The [lowerer](../compiler/src/lang/lower_ssa/state.silk)
records its spelling, the typed receiver, the address of the interface
value and the indirect call instruction. Service and ambient calls
use the same rule. Compiler-generated calls use the requested operation
name, such as `alloc`. Argument evaluation may itself make calls. The
last indirect call in the expression's emission interval is the one
associated with the record. This relies on the order of lowering and
on result reconstruction introducing no further indirect calls.

After SSA legalization the [module loader](../compiler/src/lang/verify/unit.silk)
requires a one-to-one match between these records and calls with a
method announcement. Each announcement applies to the next indirect
call in the block. A second announcement or the end of the block
before that call is an error. A call or conversion whose last
instruction lowering dropped, because no path reaches it, is left out.
The checker derives the expected contract name from the receiver type
and method spelling and finds the method
in declaration order. If its zero-based position is `m` and the target
pointer width in bytes is `w`, the function pointer must be loaded
at offset `m * w` from the table. The table pointer and the receiver
argument, after any hidden result address, must themselves be loaded
at offsets `w` and zero from the same recorded interface value.

For a generated method table
matching a local implementation, the checker requires one pointer per
declared method and an image of the corresponding size. Each entry
must have the expected offset, width and implementation symbol, with
no address adjustment or block label. Thus for the correct table base
the slot loaded for the announced method names the recorded body.
This relies on the parser, the typed declarations, the implementation
records and symbol resolution. It cannot detect a call missing from
both the records and the emitted program. The conversion check trusts
the source expression's lowering to supply its address. It does not
cover all other ways to obtain an interface value, such as receiving
one as an argument. Connecting the initialization to a later load
still depends on memory and alias reasoning. The comparisons do not
establish that every implementation was found.

These checks still rely on the argument classifications, object sizes
and the model of exclusive references. They do not establish source
argument correspondence for arbitrary function pointers or all
uses of a hidden result address. Builtins handled without staging a call
have their own rules.

The [address analysis](../compiler/src/lang/verify/keep.silk) tracks
two sets of byte offsets per argument. One describes the bytes that
may supply an address directly, the other the bytes on which a computed
value may depend. A load through a possible argument base adds its
range for each possible base. An unknown range contributes every byte.
Combining values takes the union separately for each argument. Forming
a number from a value transfers both sets into the second set. At a
join, a change in any argument's set requires another pass, even if
the union across all arguments was already the same.

Thus combining input A's first word with input B's second word
preserves both dependencies without introducing a dependence on B's
first word. The analysis retains the first eight arguments separately.
For other arguments it treats all bytes as visible. A single last bit
covers offsets of 127 bytes and beyond. If the analysis stops before
stabilizing it reports all bytes for every argument. These rules
preserve the recorded dependencies. They rely on identifying every
relevant load, write, call and observable operation.

For a helper that receives the start of a private local copy, the
address analysis can restrict which fields contribute to its return.
Every value returned directly from the first level behind an argument
contributes its bytes to the callee's observation mask. Values left in
memory also contribute before the analysis merges them into the possible
returns. The caller joins every word intersecting that mask. It uses
the whole copy for an untracked argument, empty or unbounded mask,
unknown offset, shared slot, possible write through the argument or loan
of that argument to unknown code. The restriction applies only to
first-level returns. Deeper dependencies, possible writes and retention
are still tracked separately. The argument depends on accurate summaries
of the callee's observations and identification of private storage.

When checking an interface implementation the executor may model the
private copy of an incoming aggregate as an exclusive region. Installing
an exclusive reference there is part of creating the input. Only the
setup operation with a single unconditional destination in the specified
input region gets this treatment. With `--check-solver`, the checker
reads back the field and requires equality with a separate, unsimplified
choice between the fresh base when the field is active and the old
value otherwise. A different region fails the comparison. The check
relies on the field description, its guard and the original memory
model. Every store by the implementation goes through the ordinary
write checks, even if it targets this region.

When the address analysis accepts an interface implementation, the
checker examines branch conditions, switch case tests and indirect
call targets observed in its symbolic execution and that of its
helpers. It excludes contract expressions. For a plain result, the
checker also examines the symbolic return registers. A result is plain
here when its contract describes only numeric, boolean, tag or length
fields. The checker relies on the compiler to describe all fields.

Some calling conventions have the caller supply a slot for a large
result. The checker compares the argument count and the presence of
a hidden result pointer with the implementation's signature. For a
plain result returned this way, the first argument of the call must
name the start of a local slot. This follows the function pointer on
an indirect call. The staged argument actually passed to the method
must equal that slot's base, including when an ambient default omits
the receiver. The size recorded on the call must match the full slot
size and be nonzero.

After the method returns the checker observes all bytes in that slot
using the bounded copy rule below. A shorter size cannot hide a field
at the end. This comparison can also reject a result on account of
padding. A missing slot, size mismatch or result over 128 bytes leaves
the check open. The comparison still assumes that the layout and
calling convention agree with the source type.

Before an unknown call changes memory, the checker records the actual
argument terms. These include integer arguments, since a number can
encode some or all of an address. Only the buffer argument of a
[direct synchronous system I/O call](verification.md#what-a-proof-takes-for-granted)
is exempt. Both analyses share the decision about which calls qualify.
This check covers the terms passed directly to calls the executor
reaches. It does not traverse memory behind those terms or inspect a
helper body when the executor uses only its contract.

For writes outside local slots it includes the value stored or the
fill byte, the dynamic byte count and the condition selecting a possible
destination. In an exclusive region it includes the variable part of
the offset after removing the region base. When the executor cannot
enumerate the possible destinations it can still include the value and
count. The checker collects observations separately for each goal.

For a copy that can leave local storage, the checker inspects the
source contents before changing any destination, including a local
alternative. It observes each source selection guard and variable
offset, and reads the source in groups of at most eight bytes. A
final short group covers the exact remainder. Equality of every
group implies equality of the entire byte sequence. For a variable
count, the ordinary range obligation must put the copy inside the
selected source region or require a zero count. With a known start
and region size, observing the entire suffix then covers every
possible copied prefix. This stronger requirement can also reject
copies that would leave the dependent bytes untouched.

The additional check uses the executor's existing 128-byte read limit
for the sequence or suffix. An unbounded range, absent source list,
untracked source region or gap encountered on these reads leaves a
retention obligation open. In particular, some library copies have a
runtime length and no fixed extent. This comparison relies on source
enumeration, region classification, the range obligations and the
memory reads. It cannot detect a dependency already lost from the
symbolic memory history.

Let `R(b, x)` be one observation, where `b` comprises the exclusive bases
and input variables marked as addresses by the memory model. All
remaining leaves, including the modeled contents of memory, are `x`.
The checker walks each expression in operand order and rebuilds
the affected operations with those address leaves replaced by zero.
It includes `R(b, x) != R(0, x)` in the branch comparison without any
path assumptions. Zero is used only in the expression comparison.

If this difference is impossible for every observation, then for fixed
`x` and any two choices `b1` and `b2`, both values equal `R(0, x)`.
This establishes independence for those expressions. The unconditional
comparison may also reject a result that is independent only on valid
paths. It relies on the original terms, their operand layout and the
classification of addresses. It cannot recover information already lost
during execution. It does not cover address-bearing returns, the full
memory state or termination.

For a switch let `P` be the incoming path and `E[i]` the equality with
case `i`. The remaining inputs start at `P`. Each case must receive
exactly the remaining inputs satisfying `E[i]`. Removing those inputs
leaves the conjunction of `P` and the negations of the first `i + 1`
equalities. By induction these sets partition `P` when the residual set
goes to the default. This still holds when several cases lead to the
same block with different arguments.

Adding an assumption `C` to path `P` must produce exactly `P && C`, with
a discarded path represented by `false`. When a shortcut replaces `C`
with a constant, the checker compares both expressions under `P`.
For a guard summarizing the steps since an earlier path, it checks that
adding the guard to that path reconstructs the later path.

The comparisons share a separate budget per goal. An incomplete check
prevents proof. A disagreement also withholds the witness. These checks
start with the path steps and operands supplied by the executor. They
still trust the SSA list and removal flags, the semantics implemented
by each instruction, the reasons execution can stop early, the validity
of assumptions and the selection of speculative loop states. The structural
comparisons of saved states are exported as Boolean results.

### Checking memory selection

The [memory model](../compiler/src/lang/verify/memory.silk) keeps the
writes to a region in reverse order. When two histories meet, the
checker verifies the guard and the identity and order of both histories.
When reading through the join, it compares the value selected by the
executor with a direct conditional expression over the two reads.

For a store, fill or range copy the checker inspects the new history
entry. Its operation, address, extent, payload and predecessor must
match the requested write. A store can omit the preceding entry only
if that entry is a store at the same offset, the new store covers all
its bytes, and the new predecessor is exactly the old predecessor.
Every byte in the omitted store is then overwritten. Every other
byte still comes from the same earlier history.

A range copy must record the supplied source history, region and start.
When following it, the checker independently reconstructs the source
address from its root and low part. It must remain in the recorded
region and satisfy `source address − source start = destination offset`
modulo `2^64`. This covers both literal offsets and offsets given by
terms. For a read guarded by an exact address match the offset is
zero on the selected branch. The byte membership checks below justify
the guard.

For each write considered by a read after excluding disjoint regions,
Silk reconstructs the byte offset from the read and write addresses.
The reference uses 64-bit modular arithmetic. For a known range the
checker counts the bytes in it to verify the classification as a full,
partial or absent overlap. For a symbolic range, a single guard may
select the whole value only if it agrees with the membership test for
**every** byte. Reads split into bytes undergo those checks separately.
The selected value must agree with the guard and the two alternatives.

For an offset equality the [address checker](../compiler/src/lang/verify/scalar_check.silk)
first tries to show that the difference is zero modulo `2^64`. It
starts with coefficients 1 and −1 for the two sides. It distributes
each coefficient across addition and subtraction, multiplies it by
literal factors and replaces literal left shifts below 64 by multiplication
by the corresponding power of two. Each step preserves the value of
the sum by distributivity. The checker adds constants separately and
treats every remaining term as a distinct variable by handle. If every
coefficient and the constant are zero, equality holds for all assignments.
For a one-byte range, membership is equivalent to zero offset. A guard
comparing two addresses for equality therefore suffices when either
order of subtraction gives exactly that offset.

The checker visits at most 64 nodes per attempt. A limit, width mismatch
or residual coefficient leaves the original comparison for the circuit.
The exported formula keeps the original equality even when cancellation
succeeds, so external solvers can check the rule on each application.

The checker also verifies the width of a stored value and the bits
selected by a smaller read. A fixed offset `i` selects bits starting
at `8*i`. For a symbolic offset the reference multiplies by eight before
resizing the bit index, shifting right and extracting the requested low
bits. For a read fully within a store of at most 16 bytes, this index is
at most 120 and fits the width used for the shift. For a partial overlap,
the reference assembles the bytes in increasing address order with the
lowest address least significant. Each byte of a fill must equal the fill
value. For overlapping pieces of the same unknown input, the checker
compares the equality added as a fact with direct extraction of the
corresponding bytes.

These comparisons get a separate budget. They still rely on the region
and address supplied to the read, the writes requested by the executor,
the source history it supplies for each copy and the values returned
by each alternative. They do not independently check alias assumptions,
disjoint regions, cache hits or whether every needed overlap fact was
generated. Structural checks on link identity and known ranges appear
as Boolean results in the exported question.

The [analysis of addresses kept by a method](../compiler/src/lang/verify/keep.silk)
is a separate assumption. For a counted write it includes the old
destination, the source bytes or repeated byte, and the count. The
count determines which bytes change. Reading the result can therefore
reveal information about the count even when the source is constant.
The same rule applies to SSA instructions and recognized library calls.
For an indexed read from a local array, both the contents and the
choice of element can affect the value. An indexed write adds that
choice to every local word that may change, including words that may
later be read through a shared address. A write into the caller's
result storage also carries the choice of destination.
Checking the bytes on a particular symbolic execution does not certify
that this analysis tracked every dependency through every call.

For a call, the analysis distinguishes access during the call from
possible use after return. A bit for each argument records the latter.
For every such bit in a callee, the caller includes every argument
from which the corresponding address may come. These sets grow until
stable. An unresolved ordinary external call starts with every bit set.
The [synchronous system I/O assumption](verification.md#what-a-proof-takes-for-granted)
clears only the buffer bit. A contracted interface call relies on the
implementation checks instead. A method with a possible retained
address cannot establish the interface promise. This check still
depends on the argument traces and on the completeness of the call
graph. An independent solver answering the emitted questions cannot
establish either.

### Checking every recorded obligation of a proposed proof

At dispatch, before calling the ordinary clause handler, Silk records
a possible violation for each `ensures` marker of the contract being
proved and each `requires` marker of a contract used at a program call.
The violation is the incoming path conjoined with equality of the
marker operand to zero. This uses the operand at its SSA width and
does not consult the handler's decision to record a condition. For a
`requires` marker of that contract or an `ensures` marker assumed when
using a callee, the outgoing path must be exactly the incoming path
restricted to a nonzero operand. The path recorded as the entry must
also match the path just after each assumed precondition.

For an ordinary call, the incoming path must be recorded **before**
assuming the precondition. Otherwise a violation would have to satisfy
both the precondition and its negation. This applies even when Silk
subsequently follows the callee body. When the verifier repeats a
speculative loop round it restores both the ordinary obligations and
the dispatch checks to their state before that round. It retains
the checks from the stable round. This still relies on the soundness
of the loop abstraction. [Helpers evaluated inside clauses](verification.md#what-an-expression-can-use)
use their bodies directly and have no callee contract markers.

Before accepting a proposed proof, including one with termination or
dependency conditions, Silk reads the final list of obligations directly
from symbolic execution. For each obligation it builds the conjunction
of the recorded path and the negation of the required condition.
The [proof checker](../compiler/src/lang/verify/prove.silk) asks whether
any such violation, including those collected at dispatch, can hold
together with the recorded global facts.
It uses raw operations and a fresh circuit with its own budget. It does
not use the ordinary list of solver questions, the decomposition of a
condition into cases, or the decisions to defer or skip a question.

A checked refutation covers the entire list. A possible violation or an
incomplete check leaves the result `unknown`. The count includes each
dispatched requirement on the caller, each dispatched postcondition
and each final list entry. A condition can count twice when the handler
also records it. If the handler accepts a condition immediately, its
dispatch check still counts.
For sequential clauses, the first false clause is checked under the
path where all previous clauses held. Assuming an earlier clause for
the next one therefore cannot hide that first violation.

The check still relies on the compiler to emit the correct markers and
operands, on the executor to reach them, on loop analysis to keep the
right obligations and on the validity of global facts. It does not
reconstruct missing source clauses or independently generate all
checks on operations in the body.

### Checking that a proposed proof has a possible execution

Contradictory global facts would rule out every violation. The ordinary
checks for a possible entry and a possible return can run at different
times as the verifier collects facts. In checked mode Silk requires a
single assignment satisfying the recorded entry and return predicates
together with **all final solver facts**. This applies even if the
executor recorded no obligations or both paths are unconditional.

The solver builds a fresh circuit with a separate budget. For a satisfying
answer Silk reads just the variable assignments from the circuit and uses
the word evaluator to recompute both predicates and every fact. Missing
or inconsistent evidence prevents proof. A model witnesses consistency
in the symbolic execution. An abstract loop state or an unknown call may
still have no corresponding concrete execution. One possible assignment
also cannot show that the facts admit every valid input.

### Re-evaluating solver assignments

When a solver assignment fails evaluation against the terms it was
meant to satisfy, the question stays open. Even a speculative question
can reveal this error. Silk compares the mismatch count before and after
each task. Any increase prevents a full or partial proof for that task
in ordinary and checked modes. The diagnostic identifies the affected
contract. Its callers must still account for their dependency. Other
tasks on the same worker start from the new count.

### Accepting a worker result

Before following dependencies in checked mode, the collector uses the
requested mode independently of the worker's replay budget. A proposed
full or partial proof must be fresh, include at least one branch check
for the execution frame, and report a satisfying reachability model.
The combined question must cover as many items as the clause records
and executor obligations counted before assembling it. That number can
be zero, for instance for a function with only a precondition.

The solver counts each nontrivial refutation when the original search
proposes it, before the decision to replay. For each worker task the
collector compares the change in this count with the change in confirmed
replays. They must agree for a proof. A literal false premise refutes
the question directly and changes neither count.

Missing records give `unknown` and a diagnostic. This catches a worker
skipping replay even if it supplied the final reachability model. A
count cannot detect substitution of one item for another or a missing
item in the original lists.

### Rechecking the comparisons externally

Ordinary `--smt-out DIR` includes the branch group for call arguments
and results, including comparisons of copied result bytes.
Combine `--check-solver` with `--smt-out DIR` to append one marked
SMT-LIB question per nonempty group. Integer, branch and memory comparisons
ask if any reference operation can differ from Silk's term, without
assuming that any particular path was taken. The obligation question
includes the path predicates and global facts in the formula itself.
The comment `; operations N` counts the comparisons or obligations.
An `unsat` answer rules out a discrepancy in that formula. A `sat` answer identifies a discrepancy even if both
solvers agree that the discrepancy exists. An `unknown` answer leaves
the comparison open.

Before deduplicating formulas, `compare_z3.py --check-solver` checks
that each nontrivial original `unsat` answer has a confirmation and that
incomplete replays correspond to `unknown` answers. It recognizes a
literal false assertion directly in the formula. It rejects inconsistent
records and compares the counts against the verifier report. Use a
compiler from the same checkout. The comments account for replay attempts.
Independent solvers still need to check the formulas.

The separate `; reachability` question asks for a model, so its required
answer is `sat`. Either solver answering `unsat` is a discrepancy.

After installing [Z3 for the validation tools](verification-validation.md),
run this from the repository root with a compiler built from this checkout.

```sh
python3 tools/verify/compare_z3.py "$silk" tools/verify/gaps/proof_widened_quotient.silk --check-solver --out build/integer-results -j 2
```

The command checks the exported counts against the run, asks Z3 the
ordinary queries and the extra comparisons, and saves undecided questions
under `open/`. It can exit successfully with open questions. No external
answer upgrades a Silk verdict.

For a stronger requirement on exported refutations, install the Python
package `cvc5` (tested with 1.5.0) alongside Z3 and pass
`--confirm-unsat` to `compare_z3.py`. Each Silk `unsat` that Z3 leaves
open gets a second check with cvc5 and a 15-second limit. To use
Bitwuzla for this step, install `bitwuzla` (tested with 0.11.1) instead of
`cvc5` and pass `--confirm-unsat --fallback bitwuzla`. A contradiction
returns status 1. A missing independent confirmation, or no refutations
at all, returns status 3. The tool still allows other undecided questions.
It verifies agreement about those formulas only. Run `silk verify --audit
--check-solver` separately for the verdicts on contracts and callers.

## What the checker does

[The search](../compiler/src/lang/verify/sat.silk) records every learned clause, even ones it later forgets. [The checker](../compiler/src/lang/verify/rup.silk) keeps its own copy of the original clauses before search simplifies them, and has its own assignments and clause index. The checker infers a literal only by reading a clause whose other literals are all false.

1. For each proposed lemma in order, temporarily assume every literal in it is false. Use unit propagation to look for a conflict. This is **reverse unit propagation** (RUP).
2. If a conflict occurs, every model of the preceding clauses satisfies the lemma. Undo the temporary assignments and add the lemma permanently. Reject the proof if a step fails.
3. Only after checking every lemma, assume the literals of the query and require a conflict by unit propagation. Undo these assignments too.

By induction, adding the lemmas preserves every model of the original clauses. The final conflict rules out all models satisfying the query. A query can be refuted with an empty proof when propagation alone suffices.

An empty stream `[]` has no clauses. The single word `[0]` encodes one empty clause. In the input formula this clause makes the formula contradictory. In the proof it is a lemma that must pass RUP without any query assumptions. Valid lemmas alone never suffice unless the final conflict also follows. Even after finding a conflict, the checker validates the remaining clause lengths, literals and query assumptions.

The checker reserves space to record one assignment per variable before propagation. This keeps rollback independent of allocation, even when checking a temporary assumption would otherwise exhaust memory. The checker reuses the checked prefix between calls. Additional input clauses can only restrict the models. No lemma depends on a temporary query assumption, so changing assumptions needs no new proof of earlier lemmas. Circuit construction folds literals using only permanent assignments established by the checker. Replay costs extra time outside the SAT search budget, and storage grows with the input and the learned clauses until reset. Use `silk verify --timings --no-cache` to see the counts on a fresh run. A cached proof contributes zero to both counts. The internal solver counters `certified` and `rejected` count SAT refutations accepted and rejected during replay.

## Replaying a certificate separately

Immediately after `Unsat`, take `Sat.certificate()` and call `rup.verify(allocator, variables, formula, proof, assumptions)` from `lang.verify.rup` with the variable count, original clauses and assumptions retained independently by the caller. The returned proof slice borrows solver storage. Copy it before reusing the solver if needed. This is an in-memory interface. The ordinary verification cache stores results and the command line does not export these proofs.

Both the formula and the proof are sequences of `u32` words. Each clause starts with its number of literals, followed by the literals. Variable `i`, numbered from zero, has positive literal `2*i` and negative literal `2*i+1`. The assumptions are just a slice of literals. The final conflict is implicit. A truncated clause or an out-of-range literal fails the check.

For example, the four clauses below exclude all four assignments to two variables. The single lemma says the first variable must be true. Assuming it false forces both values of the second variable from the first two clauses. Adding the lemma then gives a conflict from the last two.

```silk
const formula = [12]u32 { 2, 0, 2, 2, 0, 3, 2, 1, 2, 2, 1, 3 }
const proof = [2]u32 { 1, 0 }
expectTrue(expectOk(rup.verify(a, 2, formula[..], proof[..], proof[..0])))
```

Run the SAT tests from the repository root with a working Silk compiler.

```sh
silk test --stdlib stdlib --root compiler/src compiler/src/lang/verify/mod.silk --filter verify.sat
```

The tests compare incremental queries with exhaustive enumeration, exercise a long refutation under an assumption, replay a certificate separately, and inject bad evidence and a false search result.
