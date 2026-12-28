# Handoff: tighten `silk verify` and the borrow checker

This is for whoever continues the work, with nothing but this repository. It lists what is still open, why, and what to do about it, and it tells how to keep looking. Everything here was run on commit `8c1853876` (December 2026) and checked a second time by somebody else. A cause marked "by reading" was not tested.

How contracts work for users is in [Contracts and proofs](verification.md). The rules that the code must keep are `S13` (borrows) and `S16` (proofs) in [the invariants](invariants.md). This file is a list of work: delete an entry when it is closed, and the file when it is empty.

## Where things stand

| | |
| --- | --- |
| Standard library | 85 contracts: 63 `proved`, 22 `partial`, about 1 s. One on an interface method counts once for each implementation |
| Compiler | 17 contracts, and 3 that they rely on, all `proved`, about 4 s with `--budget 30000000` |
| Reach | 66 of 6,526 library functions and 17 of 18,348 compiler functions have a contract. Only 8 of the 1,710 library functions with `unsafe` do |
| Wrong proofs | None found inside one function: 209,000 random contracts that a run breaks, none proved. None found in the solver: 30,000 random contracts and the 1,684 questions of the real ones agree with Z3 |
| Proofs that say too little | Yes, across calls. See [below](#2-proved-can-say-less-than-you-think) |
| Borrow checker | Two ways are known for safe code to read freed memory. The two patches for them close 73 of the 82 programs that show it; the other 9 use `unsafe`. See [below](#1-safe-code-that-still-reads-freed-memory) |
| Ordinary builds | Clauses are blanked, so contracts cost a build nothing |

Contracts are proved in one place only: the release workflow, after a merge to `main`, on Linux. Nothing proves them on a pull request.

## Set up

You need Linux x86-64, Python 3.12 or newer, `valgrind`, and for two of the tools Z3 (`python3 -m pip install z3-solver`).

[`compiler/README.md`](../compiler/README.md) explains the ways to build a compiler. This one is enough here. From the root of the repository:

```sh
tools/build-stage0.sh                       # fetches the seed into build/stage0
mkdir -p build/stage1
tools/build-stage1.sh "$PWD/build/stage0/bin/silk" build/stage1/silk      # warnings C0151 are normal
silk=build/silk
build/stage1/silk --stdlib stdlib --root compiler/src -o "$silk" compiler/src/main.silk
tools/verify/gaps.py "$silk"
```

The last command runs small programs for the gaps below. On an unchanged compiler it prints one line, `133 questions, 0 broken, 81 open`, with the number of each kind. When an answer changes it prints that too. `gaps.py --list` shows all of them. Build a changed compiler under another name, so that you can compare the two. The names of the gaps below are those in the column `gap` of `tools/verify/gaps/expected.tsv`. A few have no program there, because one file cannot show them.

## Rules that must hold

1. **Unknown is never proved.** What the verifier cannot follow ends as `unknown`. A guess may cost time but never truth: prove it before it is used.
2. **An ordinary build pays nothing.** The clauses are blanked before hashing, and the compiler has the same bytes with and without them.
3. **The answer depends on the sources only.** Not on time, threads, the cache, or the order of modules. Budgets count work and not seconds.
4. **A refusal needs a reason.** When the borrow checker gets stricter, show the program that went wrong before, and look at every correct program that is refused now. `corpus.py` lists them.
5. **Compile time is guarded.** Count instructions before and after a change to `lang/borrow_check`, `lang/lifetimes.silk` or the lowering, for example with `valgrind --tool=callgrind "$silk" --stdlib stdlib --root stdlib --no-cache -fsyntax-only stdlib/text/mod.silk` (225 million today), and time a build of the compiler. Small increases for a closed hole were accepted before, up to about 2 % on small programs.
6. **Tests are dear.** Read "Tests and CI" in [`AGENTS.md`](../AGENTS.md) first. The tools in `tools/verify` are run by hand for that reason.

## What is open

Sizes are for one person who knows the code: hours, days or weeks. `PATCH` marks a change that was tried and is kept in `tools/verify/patches`. See [the state of each patch](#patches).

### 1. Safe code that still reads freed memory

These come first. No `unsafe` is needed for the first two.

**`dyn-method-gives-place-for-borrow`** (days, PATCH `dyn-place-hole`, not finished). A method behind a `dyn`, or one of an effect service, gives out a place for a plain borrow. What is stored there is not tied to the object behind it.

```silk
interface G { fn g(self: &mut Self) -> &mut &i32 }
struct A<'a> { r: &'a i32 }
impl<'a> G for A<'a> { fn g(self: &mut Self) -> &mut &i32 { return &mut self.r } }
// d is a `&mut dyn G` made of an A that lives longer than x
{ const x = Heap.new(SystemAllocator.new().allocRef(), 7)
  *d.g() = x.get() }
return **d.g()          // reads freed memory
```

- Cause: `findEnvironment` in `lang/type.silk:4941` gives a `dyn` a hidden lifetime only if one of its methods gets or gives a closure or an effect. `assignDyn` in `borrow_check/regions.silk:1038` then ties only closures of the source to it.
- Fix: give a `dyn` the hidden lifetime also if a method result leads to a place that can hold a borrow, and tie all lifetimes of the source to it for exactly these types. Look into record fields and payloads too: a result `struct W { p: &mut &i32 }` is the same hole.
- The patch refuses a second call of a method that gives a place inside a record, also when nothing is stored: `borrow_dyn_place_in_record_ok` becomes `BROKEN`. Solve this first. A likely cause, not tested: the lifetime of the place itself is taken for the hidden lifetime of the object.
- The message for a `dyn` parameter is `ClosureMismatch` (`borrow_check/cfg.silk:300`), which speaks of a closure. It needs a text of its own.
- Do not do it for every `dyn` that keeps closures. That refuses correct code (test "what gets a closure keeps what the closure borrows").

**`typed-closure-returns-captured-handle`** (hours, PATCH `typed-closure-hole`). A `move` closure whose type is written out, and whose captures have one lifetime in all, gives out a copy of a captured shared handle.

```silk
const v = u.clone()                                         // u: Arc<Mutex<&i32>>, lives longer than x
const f: fn() -> Arc<Mutex<&i32>> = move || v.clone()
f().get().lock().set(x.get())                               // u holds a borrow of x now, and nothing knows
```

- Cause: `elidedResult` in `borrow_check/regions.silk:2428` takes the lifetime of the only capture for the result. The two are then equal, so they are neither reported nor tied together. With two lifetimes a new one is made, and `V0075` is reported.
- The patch makes a new lifetime for one capture as well. It costs correct programs whose closure has a written type. They work again without the type. Take it now: a hole in safe code weighs more than a type that has to go. The better fix, which takes days, lets the written type carry the link to its captures, and can follow.
- After a change, the lines `hole -> refused` of `corpus.py` show which attacks are closed, and `CHECK` which correct programs are lost.
- A test for either hole fits next to "what gets a closure keeps what the closure borrows" in `lang/tests/mod.silk`.

**`raw-pointer-handle-without-marker`** (days, PATCH `raw-handle-hole` for a part). A handle of a library author that stores through a raw pointer behind `&self` needs a field of type `Shared` (`stdlib/runtime/sync.silk:143`). Without it, what one copy is given is lost for the others. This needs `unsafe`, but nothing tells the author. The patch finds `*Mutex<T>` and the like. It cannot find a raw pointer to a plain `T`.

### 2. `proved` can say less than you think

None of these is a wrong answer about the function itself, and most are documented in [What a proof takes for granted](verification.md#what-a-proof-takes-for-granted). They are here because a reader of `1 contract: 1 proved` expects more. Together they matter more than any solver work.

| Gap | What happens | Next step | Size |
| --- | --- | --- | --- |
| `candidate-body-not-checked` | A contract calls through a `dyn`, a function pointer, an effect or a service. The only code that it can reach divides by zero. It is `proved`. | Give each candidate without a contract a hidden goal, `ensures { true }` for every input of its types. If that is not proved, the caller becomes `conditional` and names the candidate. Begin with a note, and count how many notes the repository gets. `prove.silk:238` (`callsOf`) knows the candidates, `:527` and `:582` decide. Written clauses become code in `lang/contract_weave.silk`, and notes are printed in `verify/run.silk` and `verify/report.silk`. Count with the two proofs of [Keep checking](#keep-checking). Make it a status only when the contracts of this repository pass it. | days |
| `closure-body-given-to-contract-not-checked` | The body of a closure that goes to a function with a contract is never looked at: it can divide by zero, leave a slice or break a `requires`. | The same goal, made where the closure is created, because the captured values are known there. Closures such as `\|i\| s[i]` then need a clause on the parameter: see [closures](#5-later). | days |
| `contract-proved-says-nothing-of-callers` | `main` breaks a `requires` and the run says `proved` with status 0. | A note with the number and the places of such calls. It needs only the call graph. Then an option `--callers` that proves each such caller as if it had `ensures { true }`. | hours for the note |
| `fnptr-library-target-hides-partial`, `loop-in-pointer-from-main-called-proved` | A function pointer leads to a loop without end and the contract is `proved`, not `partial`. | Do not skip a library function whose address is taken in reachable code (`prove.silk:295`). Make a call through a pointer `partial` when a caller lies outside of what was looked at. | hours |
| `raw-pointer-extent-not-expressible`, `raw-pointer-parameter-not-asked` | A helper with a contract writes one element past the memory behind a raw pointer, or reads null. The helper and its caller are `proved`. | A predicate `@valid(p, n)` for clauses: a bound inside the function, a duty at the call. First a note where a contracted function reads a raw pointer parameter that is neither compared with null nor named in a `requires`. | days |
| `stack-not-counted` | A large local or deep recursion overflows the stack. | Add up the frames along the longest path and print a note above a limit. | days |
| `wrong-contracts-in-57-files-unseen` | The two commands of the release never reach 57 of 331 library files and 13 compiler files, among them all of `tls`. A contract there is not proved. For 17 of the 57, which only tests import, a note says so; for the others nobody is told. | Extend that note (`noteTestModules` in `verify/run.silk`) to every file below `--root` that has a clause and was not parsed. | hours |
| `no-contracts-exit-zero` | A file without contracts, such as the wrong entry file, proves nothing and ends with status 0. | Fail if a file was named and holds no contract. | hours |

### 3. Crashes and hangs

| Gap | What happens | Cause and next step | Size |
| --- | --- | --- | --- |
| `heap-of-reference-to-const-panics` | `const h: Heap<&i32> = Heap.new(al, &N)` with a `const N` crashes the compiler. The program is correct. | PATCH `heap-coercion-panic`. `heapFormOf` (`parser/core.silk:7392`) keeps the qualifier of the const, and `coresFit` (`lifetimes.silk:1954`) reads the tag of a type that is no record. | hours |
| `heapclosure-lifetime-without-closure-panics` | `HeapClosure<'static, i32>` crashes instead of giving an error. | PATCH `heapclosure-static-panic`. `parser/typespec.silk:4739`. | hours |
| `verify-small-stack-segv` | `silk verify` dies without a message on code nested a few hundred levels deep that builds. | PATCH `verify-stack`. `verify/run.silk` never calls `reserveStack()`. | hours |
| `linker-aborts-on-malformed-elf` | A damaged object file aborts the linker instead of giving an error. | `driver/elf_input.silk:1587`, `:1615`, `:1625`, `:2181` add offsets that wrap. Compare by subtraction. To see it, set `e_shoff` of an object file to 2<sup>64</sup> - 64 and link it. Then give `definesIfunc` a contract: `ensures { true }` finds this fault, and is the guard. | hours |
| `polymorphic-recursion-hangs` | A generic function or type that uses itself with a larger type argument never ends, or dies after 17 s. | `MAX_MONO_DEPTH` (`lang/generics.silk:43`) counts only nested types. Give each function instance the depth of the one that asked for it, plus one. | days |
| `build-deep-nesting-segv` | A build dies at 2,900 to 8,600 levels of nesting. | Only generated code gets there. Measure the stack as `isTooDeep` does for const functions. | days |

### 4. True contracts that are not proved

Sorted by what they block.

| Gap | Example | Next step | Size |
| --- | --- | --- | --- |
| `loop-forgets-whole-object` | A loop writes `s.a[i & 3]`, and `s.b` is forgotten. | `include` in `exec.silk:2320` takes an index made in the loop for a write to the whole object. Use the bounds of the index. They must hold in every turn. | days |
| `mutex-into-inner-unknown` | `AtomicU32.new(7).load() == 7` on a local | Let an atomic operation on an object that was never shown to anybody be a plain read or write (`exec.silk:5577`). | days |
| `mem-swap-not-provable` | `std.mem.swap` exchanges two values | Addresses of two live objects differ (`exec.silk:5136`). Not true for objects that ended, for types without size and for merged constants. A mistake here is a wrong proof. | days |
| `vec-element-with-vec-as-mut-argument` | `f(&mut rows[i])` where a row holds a `Vec` | State that the buffer that a live `Vec` owns lies outside of the object that holds the `Vec`. | weeks |
| `products-not-multiplied-out` | `a * (b + c) == a * b + a * c` | PATCH `products` | hours |
| `signed-division-negative-divisor` | `(a / b) * b + a % b == a` with `b < 0` | PATCH `negated-divisor` | hours |
| `popcount-of-joined-parts` | A rotation keeps the number of ones | PATCH `popcount-parts` | hours |
| `signed-product-bound`, `product-grows-in-both-factors`, `high-half-of-wide-product`, `division-by-unknown-sums` | For `i64`, `a, b` in -10..10 give `a * b <= 100` | Four rules for `reason.silk`. Each one needs `check_rules.py` or `fuzz_solver.py` with cases that wrap. | days each |
| `signed-division-and-high-multiply` | A signed division done with 64 bits equals the same one done with 128; the high half of a multiply | Bring both sides to one form before bits are made. It keeps two operations of constant folding without a proof. | weeks |
| `by-value-opaque-payload` | A `Result<Option<bool>, u32>` or a `[9]bool` as a parameter by value | `lower_ssa/contracts.silk:549`: a nested payload gets no facts about its bools. | days |
| `constant-table-over-256-unknown` | A table lookup with more than 256 entries | Keep the least and the largest value of the table (`memory.silk:172`). | days |
| `clause-ignores-callee-contract` | A clause calls a function with a loop, and the message asks for an `invariant` that is there | First correct the message. | hours |
| `verify-verdict-changes-between-runs` | Chains of more than 250 calls without contracts are sometimes `proved`, sometimes `unknown`. This breaks rule 3. | `MOST_ENTERED` (`exec.silk:327`): do not keep a summary that was cut off, or compute them from the bottom up. | days |
| `method-calls-own-interface-unknown`, `windows-wasm64-result-by-pointer` | A method calls through a `&dyn` parameter; a loop passes a `&mut [u8]` to an interface on Windows | What `keptBy` (`exec.silk:3747`) finds takes any address in an argument for part of the result, also if the result is a number. | days |
| `windows-i128-results`, `wasm32-addresses` | Functions that return 128 bits on Windows; nearly everything on wasm32 | Model the move of a whole vector value; give the memory model the pointer width. | hours; weeks |

Smaller ones, or with an easy way out:

- `budget-default-just-too-small`, `budget-on-products-and-division`: some questions need a little more than the default budget. Try repeating an open question once with ten times the budget, if few are open.
- `local-hashmap-insert-unknown`: `HashMap.insert` has no contract. One about its length would move the open question into one place.
- `invariant-cannot-name-borrowed`: a loop clause cannot name a slice while the loop writes through a part of it (`V0071`). A clause has no effect, so the borrow checker could let it read.
- `calls-nested-96-deep-need-contract`: a limit on purpose (`MOST_DEPTH`). A contract every 50 calls helps.
- `no-contract-on-drop`: let `drop` call a method that has the contract.
- `xor-chain-parity`: parity by shifts equals `@popcount(x) & 1`. Low value.

### 5. Correct code that is refused

All have a way out today. None is urgent.

| Gap | Way out | Size of a fix |
| --- | --- | --- |
| `heap-field-raw-store-refused`: an actor whose context has a plain `Heap` field | PATCH `heap-field-raw-store` | hours |
| `fork-ok-str-result-refused`: `forkOk` of an effect that gives a `str` | Wrap the value in a struct | hours |
| `effect-combinator-two-lifetimes`: `Effect.map`, `catchAll` and `result` over a value with two lifetimes | Use one name for both, or no combinator | weeks |
| `catch-handler-gives-handle-with-two-lifetimes` | `match run open() \|> Effect.result()` | weeks |
| `ambient-dyn-with-plain-heap-refused`, `ambient-visitor-behind-dyn-refused` | Take the plain value, a `*fn`, or `'static` | days |
| `ambient-unnamed-closure-in-type-argument` | Name the lifetime, as the message says | low value |
| `cell-in-closure-result-refused` | Capture a reference | days |

Rust refuses two more that were on this list, so they need no change: a `&'a dyn I` taken out of a list to which a shorter borrow is added under the same name, and a closure taken out of a shared cell that gets a shorter one later. Use two names.

### 6. Slow

| Gap | Time | Cause | Size |
| --- | --- | --- | --- |
| `closures-in-type-cubic` | 13.6 s for 2<sup>9</sup> closures in one type | `lifetimes.silk:1463`, `:1521` and `regions.silk:2455` build the same set of limits once per closure | days |
| `nested-generic-with-destructor-slow` | 27 s for 100 nested wrappers with a destructor | `hasHandle` starts a new search on every level. Keep its answer per type, but only once the type is complete. | days |
| `record-chain-quadratic` | 6 to 7 s for a chain of 1,500 types | The same, for the other partial searches | days |
| `large-constant-array-memory`, `quadratic-parens-and-match`, `verify-thousand-nested-loops-slow` | Only in generated code | | |

## Contracts that promise too little

A proof is worth what its `ensures` says. `mutate.py` changes one token at a time and lists the changes that no contract notices. Of 384 changes to the library, 181 go unnoticed. Some of these are equal programs, but many are not. Stronger contracts are written and proved for the weakest functions:

- hexadecimal digits, UTF-8 decoding, variable length integers, the scanners of `std.text.scan`, the byte searches of `std.simd.bytes`, the capacity rules of the hash map, the byte order writers
- in the compiler: the branch patchers of AArch64, the frame size, the entries of chained fixups, and constant folding of `And`, `Or`, `Xor`, shifts, unsigned division and signed comparisons

With `contracts-library-default` the 181 become 141, and 122 with `contracts-library-budget` as well. With `contracts-compiler`, 42 of 157 changes to the backend go unnoticed instead of 95 (`mutate.py --only backend --max 10`). See [the state of the patches](#patches). Constant folding is the most valuable: a wrong fold is a wrong program without a message.

One thing to settle first: a contract of the library that needs more than the default budget makes the proofs of every user `conditional` (`library-contract-budget`). So only clauses that the default budget proves may go into public functions. A budget that is stated next to a function would lift that.

Where unsafe code meets data from outside and has no contract at all, in the order to take it: `mem` (general, arena, system) and `collections` (vec, hashmap, bytes); then `tls`; then `net`, `fs`, `proc`; then `runtime`. A trick shows where to begin: give every function of a file `ensures { true }`, which asks for no panic and no bad access. `collections/bytes`, `os/fs`, `mem/system` and `num` are proved as they stand.

## What would tighten it most

In this order. Each step makes the next one worth more.

1. **Close the two holes in safe code.** Proofs rely on borrows being right.
2. **Make `proved` mean what a reader expects:** the first four rows of [section 2](#2-proved-can-say-less-than-you-think). Notes first, statuses after counting.
3. **Take the patches marked ready,** and the stronger contracts that fit the default budget.
4. **Guess the invariants of simple loops** (`rank2-simple-loop-invariants`, days). For a loop that counts, try `start <= i`, `i <= bound` and the measure `bound - i`. Prove each guess like a written clause and drop what fails. When the simple clauses were taken out of 55 contracts, 25 were still `proved` instead of 45, so this removes about half of the work of writing contracts.
5. **Invariants of types** (`rank1-type-invariants`, weeks). `invariant { self._len <= 16 }` behind the header of a struct, assumed at the entry of a method and proved at every return. Without it, 46 methods of the library fail on states that no program can build. Take care with callbacks and with `Err` returns: the invariant has to hold there too.
6. **Say what a call leaves alone** (`frame-clause-missing`, `rank3-separation-and-fresh-memory`, weeks). A clause `writes { out[at..at + 4] }` and a predicate for new memory. Today a contract on a small writer makes its callers forget the rest of the buffer. Way out until then: pass only the part, as in `put(out[at..at + 4], v)`.
7. **Statements about all elements** (`rank4-quantifiers-over-slices`, weeks). `all(i in 0..n) { s[i] == 0 }` as a whole clause. To prove it, take one new index. To use it, fill in only the indices that the code reads. That never gives a wrong proof, at worst `unknown`. It is what copy, fill, search and sort need: today "the first match" is proved up to 16 bytes only (`first-match-long-texts`).
8. **`decreases` for recursion** (`recursion-has-no-decreases`, days). A cycle that goes through unknown code must stay `partial`.

<a id="5-later"></a>Later:

- clauses on closure parameters (`recursion-closures-floats`)
- `silk verify --all` for functions without a contract (`checks-without-contracts`, `panic-free-baseline`). Of 358 tried, 94 are proved, 29 partial, 79 conditional, 110 unknown, and 46 fail, most on private states that step 5 rules out
- a stated reason for loops that end because another thread or the system acts. It keeps 17 of the 22 `partial` contracts of the library `partial`. The other 5 wait for a proof that a hash map always has a free slot
- a certificate for the word reasoner that a small checker can verify
- floats

Small things that help everybody (hours each): name the loop without `decreases` in the note (`partial-note-does-not-name-the-loop`, PATCH `name-open-loop`), let `--filter` match the implementing type (`filter-ignores-implementation-names`), state the budget of the compiler in its `tasks.silk` so that `silk verify -m compiler` works, and add `--target aarch64-apple-darwin` to the two commands of the release (6 s, no macOS needed, all proved today).

## Patches

They are in `tools/verify/patches`, made for commit `8c1853876`. Each applies alone with `git apply`, except where noted. None is merged. "Tested" means: the eleven code patches together passed the suites `lang` (818), `semantic`, `backend`, `driver`, the library (461) and the module cases, gave no new leak in the corpus, left compile time as it was (user time of a compiler build 20.1 s against 20.3 s), and built the compiler twice with the same bytes. Each one alone was only built and tried on its own examples. Not run: the suite `c`, macOS, and the LLVM backend. No patch adds a test, so decide which small one it needs.

| Patch | State |
| --- | --- |
| `heap-coercion-panic`, `heapclosure-static-panic`, `verify-stack` | Ready |
| `negated-divisor`, `popcount-parts`, `products` | Ready. 5,000 random contracts and 4,900 rewritten terms agree with Z3. Still open after them: a rotation by a variable amount, a comparison with a product on one side only (`a * (b + c) - a * b - a * c == 0`), and sums that are widened before the product |
| `name-open-loop` | Ready. The format of kept proofs changes, so they are made once more |
| `dyn-place-hole` | Not finished. Closes every known attack without `unsafe`, but it refuses 27 correct programs of the corpus, 25 of them new ones (`h1/`) that were written to test it. `gaps.py` reports `BROKEN borrow_dyn_place_in_record_ok`: see [section 1](#1-safe-code-that-still-reads-freed-memory). The suite `lang` does not notice. Some of these are refused today without a `dyn` too, as `c19_dyn_factory_elided` is; go through the list. When it lands, change `S13`, which names this gap |
| `typed-closure-hole` | Ready. Closes every known attack. Costs: correct closures with a written type are refused until the type is left out, 4 programs in the corpus (`h1/`). The message says so. `borrow_typed_closure_ok` reports `BROKEN` with it: that is this cost |
| `raw-handle-hole` | Ready for what it covers. It refuses two correct programs of the corpus (`h1/rh_g_read_short`, `h1/rh_g_arc_read_short`), which pass a handle with a shorter borrow under one lifetime name. The same value behind a plain reference is refused today |
| `heap-field-raw-store` | A choice. It removes a false error, and a `Heap<&'a T>` inside a struct can then be stored through a raw pointer, as a plain `&'a T` can today |
| `contracts-library-default` | Ready on Linux and macOS: 99 contracts, 77 `proved`, 22 `partial`, no slower. On Windows and wasm64, five contracts of byte searches and scanners and one of `std.text.utf8` need `--budget 5000000`. Leave these six out if that matters |
| `contracts-library-budget` | Needs `contracts-library-default` first, and `--budget 10000000`. Do not merge it before a contract can state its own budget: users of `findEither` would get `conditional` |
| `contracts-compiler` | Ready: 29 contracts instead of 17, no slower. It adds functions that only state a proof. They add about 10 KB to an unoptimized compiler and no code to an optimized one. Three functions get a new `requires`; read their callers |

Keep in mind when you write contracts for this repository:

- Write clauses without `match` and without inner braces, short enough for one line. `tools/build-stage1.sh` strips them line by line for the older compiler that builds this one.
- A contract hides the body from callers. For a small function that callers look into, such as `hex.digit`, write a second function that only states the fact.
- The order of the parts of a clause matters near the budget. Try another order before you raise it.

## Keep checking

All tools are in `tools/verify` and take the compiler as their first argument. `--help` explains the output. They end with one summary line. Status 1 means that something is wrong. The times are for 4 cores. If a tool is killed, it can leave a folder `silk-verify-...` in the temporary folder; delete it. The commands of the test suites are in [`compiler/README.md`](../compiler/README.md#checks).

| After a change to | Run |
| --- | --- |
| anything here | `gaps.py`, and both proofs (below) |
| `lang/borrow_check`, `lang/lifetimes.silk`, `lang/type.silk` | `corpus.py`, and `corpus.py --all` before a merge |
| `term.silk`, `arithmetic.silk` | `check_rules.py`, `fuzz_solver.py` |
| `reason.silk`, `linear.silk`, `blast.silk`, `sat.silk`, `solver.silk` | `fuzz_solver.py`, also with `--budget 6000000`, then `compare_z3.py` |
| `exec.silk`, `memory.silk`, `path.silk`, `keep.silk`, `flow.silk`, `cache.silk`, `lower_ssa/contracts.silk` | `fuzz_programs.py`, then again with `--seconds 600 --seed` and a new number |
| a contract | `mutate.py --only <name> --list` |

```sh
"$silk" verify --stdlib stdlib --root stdlib stdlib/tests.silk
"$silk" verify --stdlib stdlib --root compiler/src --budget 30000000 compiler/src/main.silk
```

| Tool | What it tells | What it cannot see | Time |
| --- | --- | --- | --- |
| `gaps.py` | Which gaps of this file are open, and whether the correct program next to each still has its answer. `BROKEN` is the line to look for. After a fix, `--write` keeps the new answers | Gaps that nobody has found | 8 s |
| `corpus.py` | 16,561 programs written to break the borrow checker. 984 of them read freed memory with an older compiler, and 82 still do (`hole`). `BUG`: one is accepted again. `CHECK`: a correct one is refused | Kinds of holes that nobody has tried | 1 min, `--all` 2 min |
| `fuzz_programs.py` | Random programs whose contracts are compared with real runs. A false proof, a counterexample that breaks nothing, a stale kept proof | Faults that only rare inputs show; threads, floats, vectors, containers, 32-bit targets | 47 s |
| `fuzz_solver.py` | Random contracts that Z3 answers as well, from the source text to the answer | Loops, calls, memory | 52 s |
| `check_rules.py` | Each rewrite rule against the term it started from. It tests the sources of the checkout, not the compiler it is given | `reason.silk` and what follows it | 43 s |
| `compare_z3.py` | Every question of the real contracts, asked again. `--compiler` adds those of the compiler. The weakest of the three: it missed small faults that the other two find. `--second` gives Z3 more time | Rewrite rules, small errors in bounds | 33 s |
| `mutate.py` | Changes of the code that no contract notices. A person has to say whether each is a gap or an equal program | | 31 s, `--all` 1 to 2 min |
| `coverage.py` | Files with the most `unsafe` and no contract. `--try stdlib/os/fs.silk` shows which functions of a file are free of panics and bad accesses as they stand | | 5 s |

The fuzzers were tested with faults put into the verifier on purpose. They found most of them within 10 seconds, but not all: a wrong signed remainder at one width took up to 45 seconds with `--kind numbers`, and one rare rewrite rule was missed by one seed of four. So use several seeds, and test a new fuzzer the same way.

### Look for new gaps

Tools repeat what is known. All holes in the borrow checker were found by people or agents who tried to break it, most of them after a round that found nothing. A round that works:

1. Take one rule of `S13`, or one bullet of "What a proof takes for granted", and one feature that was not combined with it before.
2. Write 20 to 50 small programs that the rule should refuse, and for each the correct twin. For a borrow: put something that lives shorter into something that lives longer, then read it with `return`.
3. Ask the compiler. Build what it accepts and run it under `valgrind`. An invalid read in a program without `unsafe` is a hole.
4. For a proof: write a contract that a run breaks, and see that it is not `proved`.
5. Reduce what you find to a few lines, and add it with its twin to `tools/verify/gaps` and to `expected.tsv`.
6. Let somebody else try to break the fix. So far almost every second review found a case that the fix had missed.

Combinations that were not tried: anonymous members in generic records or with destructors; `Fiber.join` with borrows; vectors, labels and 32-bit targets in proofs; contracts of effects that fail; the standard library as the target of a function pointer in a proof; raw pointers and slices from `unsafe` code against the bullets on raw pointers and whole slices.

## Decisions and dead ends

- **No external solver in the product.** Most contracts take less than the start of one. Z3 is for the tools.
- **Proofs run on unoptimized SSA,** so the optimizer is trusted. Its own checks are elsewhere.
- **Do not raise the default budget** to close a gap. Most questions that fail need another rule. A bigger number makes every wrong contract slower.
- **`findEnvironment` must go on counting every `Heap<T>`.** A heap value lives as long as its allocator, and hiding that opens a hole. For `ambient-dyn-with-plain-heap-refused`, add a second fact beside `FACT_ENVIRONMENT` (`lang/type.silk`) that says whether a closure is meant.
- **Contracts do not go on every function.** A contract hides the body. `ensures { true }` on a helper makes its callers know less.
- **Some refusals were kept on purpose,** such as a view `&'a dyn I` beside a list with the same name. A type cannot show the difference, and Rust refuses them too.
- **Compare builds from scratch.** A build onto an existing output with its `.elfstate` file beside it keeps functions that were removed. Delete both before you compare bytes or sizes.
- **The verifier uses the stack of the main thread.** A direct build of the compiler gives up at fewer nested levels than one made with LLVM.

## Closed since the last list

Rechecked and gone: `LocalScheduler.blockOnOk` losing what an effect borrows; anonymous C members losing borrows; a null `*fn` made in safe code; `@bitcast` to a struct with padding in constants; an internal error for a `match` arm with an endless loop; slow records with many handles.
