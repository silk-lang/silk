# Contracts and proofs (`silk verify`)

A contract says what a function expects and what it gives back. `silk verify` proves that the function keeps it for every possible input, shows inputs that break it, or says that it cannot decide. [What a proof takes for granted](#what-a-proof-takes-for-granted) lists what a proof relies on. Contracts are optional. Ordinary builds ignore them, so they cost nothing at compile time or at run time.

```silk
fn atLeast(value: u32, low: u32) -> u32
  ensures { result >= value && result >= low }
{
  return value > low ? value : low
}

fn midpoint(a: u32, b: u32) -> u32
  requires { a <= b }
  ensures { a <= result && result <= b }
{
  return (a + b) / 2
}
```

```console
$ silk verify mid.silk
mid.silk:9:13: error: this `ensures` does not hold
  in the contract of `mid.midpoint`
  with a = 1, b = 4294967295
2 contracts: 1 proved, 1 failed (1.5 ms)
```

The sum wraps, so `midpoint` returns 0 for these inputs. With `return a + (b - a) / 2` both contracts are proved. Integers in a proof behave as they do in the program: they have a width, they wrap, and a cast can drop bits.

In a project, run `silk verify` without a file. The examples below print paths as file names only.

## Write a contract

| Clause | Where | Meaning |
| --- | --- | --- |
| `requires { condition }` | function | Has to hold for every call. Nothing checks it at run time |
| `ensures { condition }` | function | Holds whenever the function returns. `result` is the returned value |
| `ensures .Ok(value) { condition }` | function | Holds whenever the function returns that variant |
| `invariant { condition }` | `while`, `while let`, `for` | Holds before the first turn and after every turn |
| `decreases { integer }` | `while`, `while let`, `for` | Gets smaller on every turn, so the loop ends. It is compared as an unsigned number, so it cannot step below zero |

Clauses follow the header. There can be several of a kind, but only one `decreases` for a loop. Each holds one expression: a `bool`, or an integer for `decreases`. The sides of an `&&` are proved one after the other, and a message points at the one that fails. A loop with clauses needs braces around its body. The words are not reserved, so existing names such as `result` or `invariant` still work. Only a parameter of a function with a contract, and a function whose `ensures` uses `result`, cannot be called that.

### Results and old values

`old(e)` in an `ensures` is the value of `e` on entry, so `e` cannot use a name that the clause binds around it. If `e` has no value for some inputs, such as `a[n - 1]` for `n == 0`, the clause fails only where it uses it: `n == 0 || result == old(a[n - 1])` is fine, and so is an `old` in a clause for a variant that is not returned then. A parameter whose type cannot be copied is gone after the call that takes it, so an `ensures` names it only inside `old(e)`, as in `result == old(file.size)`. A variant pattern covers one outcome of a `Result`, an `Option` or another tagged enum. A variant with named fields needs a `match` in the condition: `ensures { match &result { .Box { w } => *w == 3, _ => true } }`.

```silk
enum ParseError { Empty, NotADigit }

fn digit(text: &[u8]) -> Result<u8, ParseError>
  ensures .Ok(value) { value <= 9 && text.len != 0 }
  ensures .Err(_) { text.len == 0 || text[0] < '0' || text[0] > '9' }
{
  if (text.len == 0) { return .Err(.Empty) }
  const c = text[0]
  if (c < '0' || c > '9') { return .Err(.NotADigit) }
  return .Ok(c - '0')
}

struct Cursor { at: usize, end: usize }

impl Cursor {
  fn advance(self: &mut Self, count: usize) -> bool
    requires { self.at <= self.end }
    ensures { self.at <= self.end && self.end == old(self.end) }
    ensures { self.at == old(self.at) + (result ? count : 0) }
  {
    if (count > self.end - self.at) { return false }
    self.at += count
    return true
  }
}
```

The `ensures` of an `effect fn` describes a successful run. Its `result` is the plain value, and nothing is said about a run that fails.

### Loops

A loop that ends after a small fixed number of turns needs nothing. Any other loop needs an `invariant`, because the proof looks at one turn that stands for all of them. It knows only the invariant about whatever the loop changes.

```silk
fn indexOf(data: &[u8], wanted: u8) -> usize
  ensures { result <= data.len }
  ensures { result == data.len || data[result] == wanted }
{
  var i: usize = 0
  while (i < data.len && data[i] != wanted)
    invariant { i <= data.len }
    decreases { data.len - i }
  {
    i += 1
  }
  return i
}
```

Without `decreases` the contract is proved only for calls that return. That is reported as `partial`.

A loop clause can read a variable, a field or an element while the loop has an exclusive reference to it, as in `invariant { total == i }` where the loop writes through `&mut total`. It cannot borrow it again, so it cannot pass it to a function by reference (`V0071`).

The clauses of a `while let` hold before each evaluation of its condition, so they cannot use the names that the pattern binds. Here `Queue.pop` has the clause `ensures .Some(_) { self.len < old(self.len) }`:

```silk
while let .Some(item) = queue.pop()
  invariant { queue.len <= 16 }
  decreases { queue.len }
{
  sum += item
}
```

Braces in the condition of a `while let` with clauses, such as those of a struct literal, need parentheses around them. Those of `match` and `unsafe` do not.

### What an expression can use

An expression can read parameters, fields, elements and constants, and call functions. In a clause, including inside `old(...)`, Silk evaluates a helper's body directly. It neither requires that helper's `requires` nor assumes its `ensures`. The body must still produce a value safely where the clause uses it. The expression cannot change memory that the caller sees, use an ambient service, read a mutable global, or reach code without a body. Such a contract is reported as an error and stays `unknown`. There is no "for all elements": a property of a whole slice can only be stated for a length that is fixed or small.

A proof holds for all values of the parameters, though. So a property of every bit or byte goes on an empty function that takes the place as a parameter:

```silk
fn lowOnes(count: u64) -> u64 {
  return count >= 64 ? ~0u64 : (1u64 << count) - 1
}

fn everyBit(count: u64, at: u64)
  requires { at < 64 }
  ensures { (lowOnes(count) >> at & 1 == 1) == (at < count) }
{}
```

## What is checked besides the clauses

A constant index outside a fixed array is an error in every build (`V0102`). A program checks other indexes and ranges while it runs, but only at `-O0` or with `-fbounds-checks`, and optimizing builds leave these checks out. A proof does not rely on them. It shows for all code that the contract reaches:

- every index and range of a slice or an array is in bounds
- no division by zero, and no signed minimum divided by -1
- no failed assertion, `panic.die`, `@trap()` or `@unreachable()`, no `Type.payload` of another variant than the value has, and no `switch` that ends a function without a case for the value
- no use of null, also not as a function that is called
- no use of an array element that nothing has written, where some bytes are no value of its type, as for a `bool`, a reference or a function pointer. The borrow checker asks for a first value of the whole array (`V0069`), so only `unsafe` code can read such an element
- no use of a local whose memory may have been given to another one, also where the borrow checker missed it. For an array, a struct or an enum with payloads that can be when its block has ended. Any other local, such as a number, keeps its memory until the function returns, so a use between the two is not reported
- every call in program code keeps the `requires` of the function it calls. [Calls in clause expressions](#what-an-expression-can-use) use the body directly. That includes a call of a `const fn` with constants, which counts only where it is reached. Where the value has to be known at compile time, as in a `const` of the file or the length of an array, nothing is left to prove, so there a broken `requires` stops the command with an error, and so does one that the compiler cannot run

```silk
fn readU16(data: &[u8], at: usize) -> u16
  requires { at + 2 <= data.len }
{
  return @cast<u16>(data[at]) << 8 | @cast<u16>(data[at + 1])
}
```

```console
$ silk verify read.silk
read.silk:4:21: error: this index is out of bounds
  in the contract of `read.readU16`
  with data.len = 0, at = 18446744073709551614
1 contract: 1 failed (1.6 ms)
```

`requires { data.len >= 2 && at <= data.len - 2 }` cannot wrap and is proved. To check a function that has nothing to promise, give it `ensures { true }`.

**Ordinary verification checks only what contracts reach.** A `main` without a contract can break the `requires` of a function it calls, and nothing is reported. The same goes for an `invariant` in a function that no contract reaches, and for code there that does not even compile. An ordinary build finds compilation errors. [Audit mode](#audit-callers-and-coverage) checks additional callers.

## Outcomes

| Outcome | Meaning |
| --- | --- |
| `proved` | Kept by every call that satisfies the `requires` |
| `partial` | Kept by every call that returns. A loop has no `decreases`, or a function can call itself, directly or through others, or a call through an interface or a function pointer can lead to code like that |
| `conditional` | Proved, but from another contract that is not proved, or with a call that can mean a function whose `requires` nothing checks there. The message names it |
| `unknown` | Not decided. The message says why |
| `failed` | Broken. The inputs in the message were run through the function to confirm it |
| `not checked` | Nothing in the program gives a generic function its types, or implements the interface method, or only the compiler can run the instance |

| Exit status | Meaning |
| --- | --- |
| 0 | At least one contract was selected and every selected contract is `proved` or `partial`. Audits require full proofs |
| 1 | A contract or audited caller failed, or required code did not compile |
| 2 | The command line is wrong |
| 3 | Something is `conditional`, `unknown` or `not checked`, no contract was selected, or an audit or solver replay is incomplete |

A `requires` that no input satisfies would make every `ensures` true. That is reported as `unknown`, and so is a function that never returns.

**A `partial` contract says nothing about a call that does not end**, yet in ordinary mode it exits with 0. Read the notes: they name each loop without `decreases`. A recursive function is `partial` at best, because `decreases` is for loops only.

### Audit callers and coverage

```sh
silk verify --audit --timings --root src src/main.silk
```

Ordinary verification starts at the contracts reached from the entry. A proof of `half(x)` with `requires { x % 2 == 0 }` says nothing about a call to `half(3)` in an unchecked `main`. Use **`--audit`** to check that call too. For an entry with contracts, the audit lowers project bodies and checks uncontracted `main`, direct callers of contracted functions and bodies containing indirect calls. Counts for those callers are separate. They supply no postconditions to other proofs. If a possible failure depends on undescribed arguments, add a contract to the caller so that the verifier can validate the inputs. Until then it reports `unknown`. The audit allows 50,000 symbolic execution steps per uncontracted caller. Adding a contract gives a function the usual 500,000 steps and can constrain its inputs. The separate `--budget` option controls solver work.

An audit scans the source root for unimported `.silk` files containing `requires` or `ensures`. It reports the first clause in each such file. Verify those files with an appropriate entry. The scan omits `.git` and reports unreadable paths and symbolic links without descending through them. Choose a specific source root. An audit checks one build configuration and cannot cover code disabled by configuration, uninstantiated bodies, all external callers or every unsafe assumption.

An audit reports raw pointer assumptions and calls with unknown behavior. For each affected proof, Silk points to the first such call it encountered, including calls inside helpers. It names the callee when known. It treats proofs relying on them as `unknown`. An incomplete scan, missed file, partial proof or unresolved goal gives status 3. A confirmed failure takes precedence. The audit bypasses saved reports and proofs and cannot be combined with `--filter`. Ordinary verification still accepts partial proofs and the assumptions below. Both modes return 3 when no contract is selected across the requested targets.

## What a proof takes for granted

A proof is about the program as the compiler lowers it, before optimization. It relies on the compiler and on the following. If one of these is wrong, so is the proof.

- **Raw pointers are valid.** They point at values of the type that they are read as. `unsafe` says so, and dangling pointers, an index past the end of raw memory or a `u8` from outside that is read as a `bool` are not found. Neither is memory that nothing has written yet, as `malloc` or `Vec.extendUninitialized` hands it out. Two reads of one place there can give two values in the built program, while the proof counts on one, so write such memory before reading it. For a local without a value, the proof does ask that. An access that is computed from the address of a global, or of a slice or a reference in a parameter, though, has to stay inside it, also when it is chosen among several. One that is computed from a reference that came from elsewhere, as from a called function or an element of a slice, is not looked at. So `unsafe` code that goes from a field to the struct around it has to know that it gets the whole struct, and that no exclusive reference leads to the rest of it. Two raw pointers may point to the same place, but what one leads to does not lie across part of what another one or a reference in a parameter leads to. An address that is computed from one, by a distance or by clearing low bits, stays in the object that it points into. Where the program has compared a pointer with null, it must not be null where it is used afterwards. Making a reference of it, as in `&*p` or `&p.next`, is such a use, even if nothing reads through that. Neither must one be null that a function with a contract gives back: its `ensures` has to say so, as in `ensures { result.next != nullptr }`, unless the type is a reference. One that such a function leaves in memory is taken to be good, as in the fields of a container.
- **Function pointers from outside can be called.** That is a `*fn` in a parameter, in memory that a parameter leads to, or from unknown code. One that a function with a contract gives back or may have written, one out of a constant table, and one that the program sets itself have to be shown not to be null where they are called. For a table, no entry that the index can reach may be null. Passing a possibly null callback to a helper makes Silk check how the helper uses it. A helper can test for null and return a default value before calling. A closure and the methods behind a `dyn` are never null, so where a program makes a closure of a `*fn`, it has to show that for the `*fn`.
- **An exclusive reference is the only way to its target.** An exclusive reference in a parameter, also inside a struct, an enum, an array, a closure, an effect or a service, points at memory that no other parameter reaches, not even the struct that holds the reference, and at no global that the function or what it calls can change. Behind a shared reference it can be shared like the struct around it, so there it is only taken to point outside that struct. The elements of a slice are not looked at: a contract that holds only if the reference in one of them shares nothing with the others or with another parameter is `unknown`. This is a `requires` that nobody writes down. The borrow checker refuses safe code that breaks this where it sees it, and also a write through a `&mut` that lies behind a `&` (`V0078`). But it does not look at what `unsafe` code does with raw pointers, which has to keep to the same rule for parameters (`S13` in [the invariants](invariants.md)), and no proof relies on it. So whoever calls a function with a contract has to show it, and what cannot be shown is `unknown` with a message that names the two. Two references are apart only for a reason that the proof has seen: they point into different objects, at different places of one object, or the caller was given them as apart. How many bytes a reference to `void` or to a type without fields leads to is not known, so it is apart only from other objects. Where a reference came from is no such reason. One that code which is not known gave back, alone or inside a struct, that a loop or a called function chose, or that lay behind other references, may point at anything that the program had shown to that code, or at any global that has the room. A global that the program changes can also be reached by what another global holds. The same goes for what code that is not known may have kept: once such a call got the address of a local, a function that can reach such code must not get an exclusive reference to that local. A method whose interface has a contract does not count, since each implementation is checked for not keeping an address. So `r.read(buffer[..])` followed by `parse(buffer[..], options)` needs a contract on `read`, `ensures { true }` is enough, when `options` holds references of its own. Most calls pass all this without a question to the solver. Use `--audit` to include uncontracted callers described above. A function without a contract is looked into with the references that it really gets, so nothing is taken for granted there.
- **A raw pointer is no better than a reference.** Next to an exclusive reference in the same call, a raw pointer or a `&mut *p` counts as apart for the same reasons only, or because it is null. That also goes for raw pointers in memory that the called function can reach. If two raw pointers from outside never meet, a `requires` can say so: with `@cast<usize>(p) + 4 <= @cast<usize>(q)` for two `*u32`, a function may pass on `&mut *p` and `&mut *q`. How far a function goes from a raw pointer is not known, so this does not help when it passes on `q` itself. What an allocator hands out may be anywhere outside, and the `next` of a list node may lead back to the node. There, change a copy, as in `var copy = *p`, `f(&mut copy)`, `*p = copy`, or call a function without a contract, which the proof looks into.
- **An address made of a number is left to `unsafe`.** Where code turns a number, bytes, a union or a function pointer into a pointer or a reference, the proof takes it to lead to nothing that an exclusive reference in the parameters of a contract covers. It makes no difference how the code does it: with a cast, by reading memory as a pointer that was written as something else, or by adding a number to null or to a constant address. Nor does it matter where that happens: in the function, in one that it calls, in a callback, or in `extern` code that fills memory. The `Mutex` and `RwLock` of the standard library keep their value as bytes, so a pointer in one of them counts too. An address that is computed from a pointer, by a distance or by clearing low bits, is not meant. A plain cast of a number is often noticed, and the contract is then `unknown`, but do not rely on that. A method whose interface has a contract must not cast a number to a pointer if it gets the number or finds it behind an argument, other than in its own object: there the contract is `unknown`.
- **References and slices are whole.** A reference points at a whole value, also when `unsafe` code made it. A slice in a parameter, also in a struct, an enum or an array, points at as many elements as its `len` says. For that, a function that makes a slice as in `{ .ptr = p, .len = n }` has to show that the slice is empty, or that all of it lies in something whose length is known: an object, a parameter, or a slice or a reference that the function was given, read or got from a call. Else its contract is `unknown`. Only an address that was a raw pointer when it came from outside is taken to be good for any length: a parameter, what memory holds, also when a function of the program left it there, or what unknown code gave back, such as an `extern` function, an allocator or an interface method without a contract, once it cannot be null. One that a function of the program with a contract of its own gives back is not. Neither is a number, nor an address that the program got from a reference, a slice or an object, also after a loop or memory hides which one it was. A caller that passes such a pointer on in a slice has to show that it is not null, too. Nothing is known of the address of any other slice: one that the function makes itself, one that a called function gives back, one in the `self` of an interface method, or one behind another reference or slice. A slice that `unsafe` code changes by its fields, and one in the initial value of a constant, are not looked at. An empty slice can point anywhere, and a reference to a field of a packed struct need not be aligned.
- **Unknown code returns and respects its types.** Only a function that gives back `never` does not return, and that is taken from its type. Where the code is known, the proof shows it instead. This covers `extern` functions, C headers, and function pointers and interface methods whose code came from outside. A function of the program is not taken for such code just because the proof lost track of which one it is, see [calls](#calls). An `extern` declaration has to fit what the C code does: the types, and how much it writes through a pointer. `free` only frees, also if a C file of the program defines it. Such a call can give back any value of its type and change any memory it can reach. That also goes for a method behind a `dyn` when `unsafe` code changed the object meanwhile, which breaks the rules for references. It may keep an address, use it later, give it back or leave it in memory that it can reach. An allocator call is one of them, so an allocation may fail in every proof. Where the proof cannot tell which code an interface method without a contract or a function pointer leads to, it looks through the candidates in the project and the loaded standard library for loops and for calls that lead back, and is `partial` if there are any. This search alone cannot find a panic or a broken `requires` inside a candidate. When the caller supplies the code, the verifier can often follow it [through the helper](#calls). If a candidate has a `requires` of its own, nothing shows that the call keeps it, so the contract is `conditional` and the report names the candidate. It is the same for a function that the program gives to such code as a callback, alone or in memory that it passes, and for one that it left where such code can find it, as in a global. Where the proof does not know what is there, as after a loop, every function with a contract counts whose address is taken on the way and not only called or passed by name as a function pointer. The same goes for a candidate with a contract that takes an exclusive reference, unless the caller shows, as for a call by name, that the references which it passes are apart. For a function pointer the candidates come from addresses taken in loaded code. An indirect call with no matching candidate makes termination partial. Ordinary verification may miss addresses taken only in unchecked callers. A filter changes nothing about that. A contract on the method covers all of this. It does call what the program exports, and what an exported constant holds or an exported function gives back: a call of unknown code is `conditional` when that leads to a function with a `requires`, except for the functions of the C library. It makes no difference whether the program calls such code by name, through a function pointer or through an interface method.
- **System I/O releases the buffer on return.** For hosted Linux and macOS builds, Silk assumes that direct calls from `std.io` and its submodules to the system `read` and `write` bindings stop using their second argument when they return. This requires the standard library and the actual linked functions to honor that rule. The verifier checks the symbol and lowered call signature. It skips this assumption for a definition in the program or additional C sources, objects, libraries, library directories or linker options. It cannot check the final runtime binding. Possible writes and return values remain unknown.
- **Atomic operations have aligned addresses.** In a packed struct an atomic member may lie at any address. Some ARM processors stop the program at an atomic operation there, and elsewhere it may not happen in one step. The verifier does not check the alignment. It does check that all bytes of the operation lie inside of the object, and that a constant is only read.
- **There is one thread, no signal handler runs, and there is enough stack.** Silk can follow integer atomic operations on a live local slot whose address has never been exposed. Shared atomic values stay unknown. This checks sequential behavior and gives no guarantee about concurrent executions. The verifier stops at 8 MiB of local slots in simultaneously explored bodies before optimization. This conservative analysis limit excludes calls represented only by contracts and does not predict actual stack usage, spills, alignment or a platform's stack limit.
- **The optimizer is right.** LLVM 18 has a known fault on x86-64: it can compile a comparison of a number with its own rotation by 24 (32 bits) or by 48 or 56 (64 bits) wrongly. Silk keeps such comparisons away from it, except where only a `-flto=thin` link shows that a value is compared with its own rotation, or where Silk has to run Clang because it cannot load `libLLVM`.

These are not modeled. A contract that depends on one is `unknown`:

- the values of floats, also after a cast to an integer. Equal floats give equal integers, but the bits of a NaN may differ from one computation to the next. The same sum may also differ after unknown code ran, which can change how floats round
- the bytes that a `memcpy` leaves where its two ranges overlap. `memmove` allows that
- what is read through a `*volatile`, `&volatile` or `[]volatile`, which can be another value each time, also for a whole struct or array
- functions with a `restrict` parameter, and calls that can return twice, such as `setjmp`
- on targets with addresses of 32 bits, such as wasm32: parameters and results with a reference, a pointer or a slice in them, interface values, and code that takes the address of a function. Contracts about numbers are checked as elsewhere
- products and quotients of integers wider than 128 bits, and calculations with SIMD vectors. A function that only passes vectors on is modeled, such as one that returns a record of two `f32`, or 128 bits on Windows
- what a mutable global holds, which can be any value on entry
- a write through one object at an address that was computed from the address of another
- an index into an array whose type does not say its length, such as an `extern` array of a C header
- memory that the program takes for another type, when not all bytes are a value of one of the two: a `bool`, an enum with payloads, an integer of an odd width, a reference, a slice or a `*fn`. That is so for a cast between two pointers or references, such as `@cast<*u8>(&mut flag)`, and for a `union` with such a member. It is also so when the two halves are in different functions: one turns `&mut flag` into a `*void` or a number, or puts it into a `union`, and another one makes a `*u8` of a `*void` or a number and can write there. A cast is not needed for that: a `*bool` that is passed on as a `*void` counts just as well. The same goes for a `memcpy` of pointers to other pointers, for a function or a variable that two modules or a C header declare with different types, and for a function pointer that comes back with another signature. What leads to a member of a struct, to an element of an array or to what a variant holds also leads to what lies beside it once it is a raw pointer. That may be a reference that was lent to another function, one that a pattern gives, or the `ptr` of a slice. So together with a step such as `p + 1`, a cast to a larger type or a `memcpy` of more bytes than the place has it counts as well. So does a raw pointer to what an enum holds, which still leads there when the enum holds something else, and a member that a function of the C library fills through a `*void` or a `*char`. The checks above follow a pointer from one type to the other, and there are more ways than they know. So one more rule needs no such way. It applies when code outside of the standard library writes through a raw pointer, or hands one to `extern` code or the standard library, also in a struct or a global, and the program has something that not all bytes are a value of where a pointer can lead. That can be a `bool` in a struct whose address it takes, in a global, behind a parameter or a pointer in memory, or in a value with a destructor. The two count as meeting unless what it writes is of the same type, or of a struct with the same member. That exception is not made for a pointer which was made of a number, or of a `*void` that was moved, nor where the program makes pointers to two types with that member out of `*void` or the like. An address that becomes a number counts if `extern` code gets numbers of that size. A write of a `u8` through a `*u8` and a `&mut` of a struct with a `bool` are enough for the rule. What `extern` code gives back counts like what it gets, and a function of the C library that fills something with a `bool` always counts. `read`, `recv`, `snprintf` and a few more are taken to stay in a slice of numbers whose `ptr` and `len` they get, as in `read(fd, to.ptr, to.len)`. An atomic sum on a `bool` and a look into what a closure captured count too. In a function that does this, or reaches code that does, a loop or a call may leave something there that is no value of its type, so nothing is taken for granted about what the function reads after that, and a call through a contract is `unknown`. In a `union` of a raw pointer and something else, a loop may leave null, but a call through a contract counts as leaving a good pointer, as everywhere. What was there when the function started counts as good, unless the initial value of a global or constant that it uses holds the address of something of another type. A `memcpy` from one place to another of the same type is no such case, and neither is an interface value that is kept as two words. Code behind an interface method or a function pointer counts like other code that the function can reach. What `extern` code does counts only if it gets such an address. An allocator that the program brings itself is taken to leave the memory alone that it hands out, and two words that become an interface value are taken to belong together. The proof does not know whether the two halves ever meet, so a program that keeps different things behind `*void` can get an `unknown` without reason. Typed pointers, and contracts on the functions in between, help
- casts that take memory for another type: `@cast<&bool>(byte)`, or a `@bitcast` to a struct or an array with a `bool` or an integer of an odd width in it. The other way round, a contract about the raw bytes of an element of a `&[bool]` or `&[i7]` can fail with a byte that no such element has: a proof knows what an element can be once the code reads it as its own type
- addresses of 32 bits: for such a target most contracts about references and slices are `unknown`

When comparing pointers, Silk can distinguish the starts of two live, nonempty objects with known sizes. This rule covers exclusive parameter regions and local storage with explicit lifetime markers. It leaves shared references, expired slots, zero-sized values, constant objects and one-past addresses out of the comparison.

For a lookup with many possible offsets in a constant table, Silk can use the smallest and largest unsigned values of the possible reads. This can prove a range such as `result < 257` even when the exact value for each index is unknown. Silk skips this step for tables containing pointers and for scans that would exceed a total of 1 MiB per proof. A partial scan supplies no bounds.

For a proof, a plain `enum`, one without payloads, may hold any value of its integer type, although only `unsafe` code can make one that has no name. One with payloads always holds one of its variants, unless `unsafe` code of the program wrote its tag, and that is none with a payload of the type `never`. Nothing is known of the tag if two variants have the same number. A contract about its number can fail with a value that has no name. So can one of a function that ends in a `switch` with a case for every name and no `default`: the program traps there for any other value. A `match` takes its last arm then.

## Calls

A call to a function with a contract usually goes through that contract. The caller proves the `requires`, then uses only the `ensures` for the result. What the function writes through a `&mut T` or `&mut [T]` stays inside that value or slice, so the rest of an array keeps its content when a part of it is passed on. Through a raw pointer the function may write the whole object. The same goes for a reference or a slice inside a struct: a caller that has to know what is next to it passes the slice as an argument of its own. A function without a contract is looked into at each call. If the address of the called function is a choice of up to eight functions of the program, as with `isUp ? next : last` or a small constant table, each of them is looked into.

When a raw pointer argument has a known origin, such as a slice, local object, choice of addresses or null, the verifier can check the helper's body with that argument after checking its preconditions. This can catch a null read or a store beyond the caller's slice even when the helper's own contract assumes a valid pointer. Raw pointers with unknown extent still require care.

**Passing a callback can require checking the helper’s body too.** For example, suppose `apply(f, x)` has `ensures { true }` and returns `f(x)`. Its proof alone cannot check a closure supplied later. At `apply(|x| 10 / x, 0)` the caller checks the helper’s preconditions and follows the call with that closure and its captured values. The division fails in the caller’s proof. The same rule covers known function pointers, interface method tables, effects and services. A function pointer with a contract of its own can use a separate proof. The caller then depends on that proof, including any limits on termination.

The verifier follows callbacks in slices, including constant slices, and looks behind references and typed pointer fields. It also checks a helper's body when the return type can carry code. For example, `ensures { result != nullptr }` alone cannot tell the caller whether `result(0)` divides by zero. The verifier keeps the return type even when the helper's contract ignores the result.

When an index or a branch can select a function in the program, Silk checks up to eight alternatives individually. For a mix of known and unknown functions, Silk must rule out each unknown branch to prove the call. A known branch can still provide a counterexample. If it loses track of a function of the program, the call makes the result `unknown`. That happens when the choice or the constant table is too large, when a loop or a called function chose it, when it lay in memory that code from outside may have changed, when it went through a number, a raw pointer without a type or an ambient service, and when a helper with a contract may find it in a global or behind what it gets. So a callee that was not there when the function started is code from outside only if nothing that runs takes the address of a function with the same number and kinds of parameters and results, other than to call it or to pass it by name. The same goes for the method tables behind a `dyn`. What a helper with a contract gives back or writes still counts as code from outside when neither its arguments nor the memory that it can reach had any of the program, and the helper leaves none of its own. What the caller of the proven function supplies, in a parameter or in a global on entry, is code from outside. See [what a proof takes for granted](#what-a-proof-takes-for-granted).

```silk
fn next(x: u32) -> u32
  requires { x < 1000 }
  ensures { result > x }
{
  return x + 1
}

fn twice(x: u32) -> u32
  requires { x < 500 }
  ensures { result == x + 2 }
{
  return next(next(x))
}
```

```console
$ silk verify calls.silk
calls.silk:12:15: error: cannot show that this call keeps the `requires` of `calls.next`: too little is known of what `calls.next` gives back or writes; say it in an `ensures`
  in the contract of `calls.twice`
calls.silk:2:3: note: this is what the call has to keep
calls.silk:10:3: error: cannot show that this `ensures` holds: too little is known of what `calls.next` gives back or writes; say it in an `ensures`
  in the contract of `calls.twice`
2 contracts: 1 proved, 1 unknown (1.8 ms)
```

`ensures { result == x + 1 }` on `next` proves both. For the same reason a new contract on a helper can turn a proved caller into an unknown one.

A run covers the contracts of the project, and what the project implements of interfaces of the standard library whose methods have contracts. Contracts of the standard library that these proofs rely on are proved too, and counted separately. The rest of the library is left out. To verify a library module itself, name its file.

The project is what its targets import. A run without `--target` goes through every target of `tasks.silk` and names each one. For a project, a failed target takes precedence over an undecided target. An ordinary run can skip targets without matches when another target has matching contracts. An audit requires each target to have contracts. A module with contracts that only a `test import` reaches is named in a note and not checked, unless you name its file. A test import that cannot be read is named as well.

### Generic functions

Each instance is proved on its own, since `T` decides widths and layouts. The message names the types.

```silk
fn fits<T>(value: u64) -> bool
  ensures { !result || value <= 255 }
{
  return value <= Type.sizeOf<T>() * 255
}

fn main() -> i32 {
  return fits<u8>(3) && fits<u32>(3) ? 0 : 1
}
```

```console
$ silk verify fits.silk
fits.silk:2:3: error: this `ensures` does not hold
  in the contract of `fits.fits<u32>`
  with value = 256
2 contracts: 1 proved, 1 failed (1.6 ms)
```

A generic function that nothing instantiates is `not checked`. An instance of a `const fn` counts also when all of its calls have constant arguments, so that the compiler replaces them with their values. If the code of such an instance cannot be in a program, for example because it fills a `StaticVec`, its contract is `not checked`, with a line of its own. The contract of a public one can only use public names, as its body does.

### Interfaces

The contract of an interface method binds every type that implements it. Each implementation in the program is proved against it, and a call through the interface relies on it.

```silk
interface Source {
  /// Copies at most `out.len` bytes and says how many.
  fn read(self: &mut Self, out: &mut [u8]) -> usize
    ensures { result <= out.len }
}

struct Broken { left: usize }

impl Source for Broken {
  fn read(self: &mut Self, out: &mut [u8]) -> usize {
    _ = out
    return self.left
  }
}

fn readTwice(source: &mut dyn Source, out: &mut [u8]) -> usize
  ensures { result <= out.len }
{
  const first = source.read(out)
  return first + source.read(out[first..])
}
```

```console
$ silk verify source.silk
source.silk:4:5: error: this `ensures` does not hold
  in the contract of `source.Source.read` as implemented by `source.Broken.read`
  with out.len = 0, self.left = 1
source.silk:18:1: error: `source.readTwice` relies on the contract of `source.Source.read`, which is not proved
2 contracts: 1 conditional, 1 failed (1.8 ms)
```

The default methods of an ambient interface have to keep its contracts as well. A method that implements one must not keep an address that it is lent, neither in `self` nor behind another argument, and may give one back only if the return type holds an address. Passing that address to external code that may keep it makes the implementation `unknown`, even through a helper. A caller sees only the contract of the interface and depends on every implementation passing this check. If no type of the program implements the method, its contract is `not checked` and its users are `conditional`. A method can have a contract only if the interface works behind `dyn` and the receiver is `&Self` or `&mut Self`. An implementation can have a contract of its own for direct calls. If its `requires` asks for more than the interface does, that is not reported, unless the method of the interface has no contract at all: then a call through the interface is `conditional`. A call that the type or a generic bound resolves goes to the implementation. Its body or its own contract decides there, and the `requires` of the interface is not checked.

## Help a proof

- **The loop is the usual reason.** "The `invariant` of a loop says too little" means that something the loop changes is not described. Name every changed variable that matters afterwards, and bound every index.

  ```silk
  fn count(data: &[u8], wanted: u8) -> usize
    ensures { result <= data.len }
  {
    var found: usize = 0
    for (var i: usize = 0; i < data.len; i++)
      invariant { found <= i && i <= data.len }
      decreases { data.len - i }
    {
      if (data[i] == wanted) { found += 1 }
    }
    return found
  }
  ```

  With `i <= data.len` alone the `ensures` is `unknown`, because `found` could be anything.
- **Write bounds that cannot wrap.** Prefer `at <= len && n <= len - at` to `at + n <= len`.
- **Say what a type always keeps.** A proof starts with any values in the fields of a parameter, private ones included. If a function is right only because the methods of a type never leave a length above a capacity, for example, the contract can be `failed` with a state that no program gets to. A `requires` rules such a state out.
- **Split a function.** Give the hard step a function of its own with a `requires` and an `ensures`. Its proof does not see the rest, and its callers do not see its body.
- **Fill a new `Vec` through a helper.** A new vector has no memory yet, and an `invariant` cannot say when that changes, since its fields are private. In a function that gets the vector as a `&mut Vec<T>`, its length is enough:

  ```silk
  import std.collections.vec { Vec }
  import std.mem.allocator { AllocRef }
  import std.mem.layout { AllocError }

  fn addEvens(out: &mut Vec<u32>, xs: &[u32]) -> Result<bool, AllocError>
    requires { out.len() == 0 }
    ensures .Ok(_) { out.len() <= xs.len }
  {
    for (var i = 0usize; i < xs.len; i++)
      invariant { i <= xs.len && out.len() <= i }
      decreases { xs.len - i }
    {
      if (xs[i] % 2 == 0) { try out.push(xs[i]) }
    }
    return .Ok(true)
  }

  fn evens(a: AllocRef, xs: &[u32]) -> Result<Vec<u32>, AllocError>
    ensures .Ok(v) { v.len() <= xs.len }
  {
    var v = Vec<u32>.new(a)
    try addEvens(&mut v, xs)
    return .Ok(v)
  }
  ```
- **Say what a helper gives back.** "Say it in an `ensures`" names the function whose contract is too weak.
- **Raise the budget last.** "The solver gave up" usually comes from multiplying or dividing unknown numbers. Rounding to a multiple, as in `n / size * size`, and counting elements, as in `count * size / size`, are fine, but products of products are not. A small multiple of `--budget` is worth a try. If that does not help, change the contract: use a narrower type, a bound in `requires`, or a statement without the product.

## Options

| Option | Effect |
| --- | --- |
| `--filter <text>` | Match text in a contract name such as `main.twice` or an implementation name such as `util.Small.area`. A selected caller still requires all implementations it can use. |
| `--budget <n>` | Units of solver work for one question, 600000 by default. One contract may use 800000 in all, or `n` if that is more |
| `--audit` | [Check callers, coverage and assumptions](#audit-callers-and-coverage) |
| `--check-solver` | [Check integer translations, paths, memory selection, proof obligations, reachability and solver refutations](proof-certificates.md#checking-the-original-solver-question) on fresh circuits. Skip cached proofs and reports |
| `--timings` | Print phase and contract times, cache hits and the number of SAT refutations checked and rejected on this run |
| `--smt-out <dir>` | Write the questions of each contract as SMT-LIB 2. A run over several targets makes a directory for each one in `<dir>`, and a run over the members of a workspace one for each member |
| `--no-cache` | Prove everything again |
| `-j <n>` | Limit parallel work |

`--root`, `--stdlib`, `--cfg`, `--cache-dir`, `-g` and `-O` work as for a build, and `-m <member>` selects a [workspace](workspaces.md) member. In a project, `--target <name>` selects one target of `tasks.silk`. With a file, `--target <triple>` names the platform, which is the host otherwise.

A proof holds for the code that one configuration compiles: one platform, because the size and layout of types depend on it, one set of `--cfg` flags, one `-O` level, and with or without `-g`, because `static if` can ask for `Build.cfg`, `Build.optLevel` and `Build.debugInfo`. The flags for checks at run time (`boundsChecks`, `boundsTraps`, `boundsDropped`) are not set in a proof at any level. Verify a release with the `-O` it is built with. In a project all of these come from the target. `Build.isTest` is false in a proof, so code that only a test build has is not checked. For `x86_64-pc-windows-msvc` some contracts of the standard library, such as that of `std.encoding.protobuf.readVarint`, need more than the default budget, and others, such as those of `std.io.effects`, cannot be decided yet. Proofs that rely on them end with status 3.

C sources, objects and archives of a target are unknown code. If one of them defines a function of the C library such as `exit` or `memcpy`, that function is unknown too. Libraries that `-l` names are not looked into.

The budget counts work, not time, so a slow machine decides the same contracts as a fast one. What comes before the solver is bounded in the same way: a contract whose code takes too many steps to follow is `unknown` because "there are too many paths", which a larger budget does not change. Each of these limits is reported once for a contract, with the number of other checks that it leaves open.

## Caching

Proofs are kept in the [compiler cache](workspaces.md#cache-locations).

- When no file changed, the last report is printed again. The summary says "no change".
- After an edit, a contract is proved again only if code or data that it can reach has changed. That includes the bodies of functions with contracts of their own, because a proof looks up what they write and whether they can call back. Comments, moved lines and renamed locals change nothing.
- Only `proved` and `partial` are kept. Everything else is tried again, so messages always point at the current source.
- Everything that `silk verify` reads from the cache has a checksum. A damaged entry counts as missing, and so does one of an ordinary build, which neither writes nor looks at checksums. So the first run after a build reads the modules again. Builds do not see damage, so use `--no-cache` or remove the cache if a disk is suspect.

```console
$ silk verify --timings calls.silk
0.0 ms  cached  proved  `calls.next`
0.0 ms  cached  proved  `calls.twice`
0.3 ms  discover
0.9 ms  load
0.0 ms  prove
1 of 1 modules parsed, 4 functions lowered
2 contracts: 2 proved (1.4 ms)
```

An ordinary build replaces every clause with spaces before it hashes or parses the file. Editing a contract therefore recompiles nothing, and the executable is the same with or without contracts. It also means that only `silk verify` finds a mistake inside a clause.

**A clause of a loop cannot change the program.** A proof has to be about what an ordinary build runs. So a clause is an error (`V0113`) if the function would do something else without it. That happens if a clause is the only code in a closure or an effect that uses a variable from outside, because the closure then holds less without it. Use the variable in the body too, or keep what the clause needs of it in a local variable there. `Type.id` of a type that is declared in a generic function with such clauses is an error for the same reason.

## How it works

This part is for people who change the verifier. The compiler has contracts in its own sources, which [`compiler/README.md`](../compiler/README.md#contracts-of-the-compiler) tells how to prove. The code is in `compiler/src/lang/verify/`. The rules it must keep are in [invariant `S16`](invariants.md).

1. **Weave.** In a verify build, `lang.contract_weave` turns the clauses of `f` into a function `f$contract` between lexing and parsing. It states the `requires`, calls `f`, and states the `ensures`. Loop clauses move in front of the loop condition. Type checking, borrow checking and lowering then see ordinary code.
2. **Lower.** The contracts in scope ask for their functions, and those for what they call, across modules. Each body becomes SSA, without optimization. Nothing is compiled or linked.
3. **Execute.** The executor runs `f$contract` once with symbols for the inputs. Paths are merged where they meet and not listed one by one. Whatever has to hold becomes an obligation, with the path it was met on. What the executor cannot model becomes an obligation that cannot be met.
4. **Decide.** Values are bit-vector terms that are simplified as they are made, so many obligations become `true` right away. For the rest, a step over whole words finds contradictions between linear facts. What is left goes to a SAT solver, bit by bit.
5. **Confirm.** When the solver finds inputs, the same executor runs them as numbers. Only inputs that really break the contract are reported as `failed`.

**Checking the verifier.** Every UNSAT answer from the SAT engine goes through an [independent refutation checker](proof-certificates.md). A rejection prevents a successful proof. The counts exclude cached proofs and reasoning that never reached SAT. The translation from Silk to clauses still needs independent checks. See [validation campaigns](verification-validation.md) for execution comparisons, mutation tests and Z3 checks, and [arithmetic proofs](verification-arithmetic.md) for the rewrite rules.

**Loop writes.** For a changing offset, the executor can forget a bounded range of bytes. It uses a bound from the term or asks whether the actual write can extend beyond a small prefix on its path. It repeats the check as the loop state widens. An inconclusive bound leaves the whole object unknown.

**Why SSA.** The lowering already defines widths, casts, enums, effects and destructors. A verifier for the syntax tree would define all of that a second time, and could differ from the program that runs.

**Why an own solver.** Most contracts take well under a millisecond, less than it takes to start an external solver. The obligations are also narrow: fixed widths, few variables, mostly bounds. An own solver works in the process and on every host, with nothing to install.

**Cache keys.** The key of a proof covers the SSA of everything that can be reached from the contract, including data and method tables, and the names that have no body. It also covers the compiler and the budget. Source positions are left out. Whatever a proof reads must be in the key. `cache.silk` walks the fields of an instruction by reflection, so a new field is part of the key by itself. What a proof relies on is looked at again on every run and is not part of its record.

| Look in | For |
| --- | --- |
| `lang/contract_clauses.silk`, `lang/contract_weave.silk` | What counts as a clause, and the code it becomes |
| `lang/lower_ssa/contracts.silk` | Markers in the SSA for clauses, bounds and the shape of parameters |
| `shape.silk` | The shape of parameters and arguments in the names of these markers |
| `clauses.silk`, `homes.silk`, `values.silk` | Whether the SSA of a contract holds each clause of the source, reads the parameters it names and computes what it says |
| `loops.silk` | Whether the SSA of a body holds the clauses of its loops |
| `twin.silk` | Whether a body with clauses does the same as without them |
| `types.silk` | Whether what a marker says about a value follows from its declared type |
| `sites.silk` | Whether the markers inside a body fit the typed expressions they stand at, and none is missing |
| `run.silk`, `audit.silk`, `report.silk` | The command, its scope, the messages and the exit status |
| `load.silk`, `unit.silk` | Finding and lowering the functions that proofs need |
| `names.silk`, `foreign.silk` | Symbols that a module names itself, and what C sources and linked files define |
| `program.silk`, `graph.silk` | The functions, data and contracts that a proof may look at, and what leads to what among them |
| `prove.silk`, `cache.silk` | Parallel proofs, what they rely on, and what is kept |
| `contract.silk` | From obligations to an outcome, and counterexamples |
| `exec.silk`, `memory.silk`, `plan.silk`, `path.silk` | Running a function on symbols: instructions, memory, loops, paths |
| `flow.silk`, `keep.silk` | What a called function tells about its arguments, and which addresses it keeps, gives back or writes behind |
| `term.silk`, `arithmetic.silk`, `solver.silk`, `reason.silk`, `linear.silk` | Terms, integer instructions as terms, and the steps over whole words |
| `blast.silk`, `sat.silk`, `rup.silk` | Bit-level translation, search and independent checking of SAT refutations |
| `smtlib.silk` | Questions as SMT-LIB 2 for another solver |

### Check the solver against another one

`--smt-out` writes one file per contract. The answer that Silk found follows each question as a comment. Compare them with any solver for SMT-LIB 2, such as Z3:

```sh
rm -rf questions  # files of contracts that are gone would stay
silk verify --smt-out questions calls.silk
for file in questions/*.smt2; do
  diff <(grep -E '^; (sat|unsat|unknown)$' "$file" | cut -c3-) <(z3 "$file") || echo "$file"
done
```

An answer of `unknown` on one side is no contradiction. `sat` against `unsat` is a bug in one of the two. This checks the solver only, and not the rules in `term.silk` and `arithmetic.silk`, which simplify a question before it is written. A question that they decide is not written at all. `tools/verify` has tools that cover them, and others that compare proofs with what programs do. The executor is checked by contracts with a known outcome in `tests.silk`, which hold wrong contracts next to right ones.
