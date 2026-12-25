# Bounds checks make LLVM `-O0` builds slower

For the compile time work. Written 2026-12-25.

**Problem.** Since `50d06af2e`, `-O0` builds check every index. With the direct backend on x86-64 Linux, other savings in the same landing pay for that in most larger programs. With `--backend=llvm -O0` it does not: a server takes 1.3% more instructions, 40 small modules 8%, and code that does little but index up to 3.5 times as many.

**Wanted.** LLVM `-O0` at or below `71b9eca08`, with the checks on and the message unchanged (`panic: main:3:12: index 5 is out of bounds for length 2`). The owner has been asked whether the checks may stay on there by default and has not answered yet.

**Start with** the first two leads: skip repeated checks for LLVM, then try one failing block per function.

## Numbers

Million instructions, cold, `--no-cache -j1 -O0`, release builds, x86-64 Linux, LLVM 18.1.3. Before is `71b9eca08` (#3527), after is `50d06af2e`. Today's `main`, `57ffedd8a`, adds only one line for macOS.

| Program (`gen.py`) | LLVM before | LLVM after | | After, no checks | Direct before | Direct after |
|---|---:|---:|---:|---:|---:|---:|
| `str1`: one index | 30.1 | 59.1 | 1.96× | 29.8 | 2.3 | 6.3 |
| `str2000`: `s += x[u]` on a `str` | 434.3 | 1015.7 | 2.34× | 408.8 | 109.6 | 98.2 |
| `slice2000`: the same on a slice | 403.6 | 978.5 | 2.42× | 382.0 | 97.3 | 87.7 |
| `field2000`: `s += p.c[u]` | 385.5 | 1035.4 | 2.69× | 378.7 | 75.1 | 75.3 |
| `fieldvar2000`: `s += p.c[u + j]`, all different | 424.6 | 1500.2 | **3.53×** | 414.9 | 93.0 | 94.4 |
| `small2000`: 2000 functions with two indexes | 1552.9 | 2661.8 | 1.71× | 1513.0 | 366.6 | 336.6 |
| `mods`: 40 modules, mostly indexes | 344.5 | 446.4 | 1.30× | 336.7 | 68.2 | 64.7 |
| `plain2000`: no index | 323.2 | 321.3 | 0.99× | 319.4 | 48.8 | 44.0 |

Two more, from programs that are not in this directory: the HTTP server 7,818 → 7,919 (+1.3%), and 40 modules with ordinary code 949 → 1,021 (+7.6%).

So there are two costs:

- **Fixed, 29 M:** `std.panic`, with the code that builds the message, goes through LLVM once in a cold build.
- **Per check, about 0.31 M** in `field2000`.

## Where the time goes

`field2000` under callgrind, inclusive, million instructions:

| | No checks | Checks |
|---|---:|---:|
| Whole compiler | 378 | 1,033 |
| All LLVM code generation passes | 243 | 800 |
| `LiveVariables` | below the listing | 195 |
| `SelectionDAGISel` | 26 | 96 |
| `LiveIntervals` | 6 | 53 |

`checkBounds` (`compiler/src/lang/lower_ssa/silk_features.silk:2842`) gives LLVM a compare, a branch, a block that calls `__silk_bounds_fail(place, index, limit)`, and a block to go on in. One block of 2000 lines becomes 4001 blocks. Since `KEEP_REGISTERS` (`llvm_native.silk:690`) turns on the optimizing register allocator at `-O0`, liveness is computed over all of them.

The direct backend on x86-64 Linux does not have this problem: there a check is one instruction, `Operation.Check`, and the failing paths are at the end of the function (`backend/x86_emit/checks.silk`). `checksInPlace` in `lang/driver.silk:5943` turns that on.

## Forms of the check, in LLVM alone

`ir.py` writes the same function without checks and with nine forms of the check, compiled with `llc-18 -O0 -optimize-regalloc` and `optnone`, close to what the compiler does. 2000 checks, million instructions; "extra" is on top of no checks. The speed of the programs was not measured.

| Form | Total | Extra | Code, bytes |
|---|---:|---:|---:|
| No checks | 306 | | 6,054 |
| **Today:** own failing block, call with three arguments (`own`) | 788 | 482 | 48,061 |
| Own block with only a trap (`owntrap`) | 496 | 190 | 22,054 |
| One failing block; place, index and limit stored to stack slots before each branch (`sharedslot`) | 492 | 186 | 68,072 |
| Own block, call with the place only (`ownplace`) | 612 | 306 | 38,061 |
| Own block, index and limit through a slot (`ownslot2`) | 825 | 519 | 72,076 |
| Call of a check function, no branch (`call`) | 881 | 575 | 44,091 |
| The same with `preserve_mostcc` (`callpm`) | 1,104 | 798 | 36,064 |
| Inline assembly (`asm`) | 3,759 | 3,453 | 30,054 |
| One failing block with phis (`sharedphi`) | 4,132 | 3,826 | 48,052 |

With LLVM's fast allocator (without `-optimize-regalloc`) today's form takes 448 instead of 788 and no checks 133 instead of 306, but the code of today's form grows from 48 to 124 KB.

## Leads

None of these is tried in the compiler.

1. **Skip repeated checks for LLVM.** The direct backend drops a check that an equal one already covers; the LLVM path keeps it. In `field500`, LLVM's program has 500 conditional jumps and direct's fewer than 100. This helps real code that reads `a[i]` several times. It does nothing for `fieldvar2000`.
2. **One failing block per function, values in stack slots.** About 60% less extra time in `llc`, and the message stays. It costs three stores for each check at run time and larger code. Do not use phis: that form is quadratic.
3. **A trap for each check and a table from its address to the place.** Also about 60% less, with the smallest code. It needs a signal handler, and the index and limit of the message would have to come from registers.
4. **The fixed 29 M.** Shorter message code, or code for `std.panic` that is already compiled. `silk warm` already gives a cache hit in the modes tested (direct); LLVM `-O0` was not tested.

Tried and kept: the branch has no `expected` hint at `-O0`. With the hint LLVM made four instructions of a compare and jump.

## Smaller rows that are also slower

- **LLVM `-O0`, an edit that only moves lines:** 2.7 → 33.1 M in 40 modules. The table of places changes, so the program is linked again; before, the link was skipped (`[3/link] SKIP`). LLVM `-O2 -fbounds-checks` also links again. Writing the table into the program in place, as direct `-O0 -g` does through `elf_patch`, would avoid it.
- **LLVM `-O0`, other edits of one of 40 modules:** +2.4% to +8.8%.
- **Direct for ARM Macs:** the one-instruction check is only for x86-64 Linux. Cross-compiled with `-c`, where a failed check only traps, `field2000` is 101.3 → 119.3 (+18%) and `small2000` 389.7 → 397.8 (+2%); `str2000` is faster (134.2 → 121.6). A full build with the message could cost more. Not run on a Mac.
- **Direct, small programs that index:** +4 M once (2.3 → 6.3 M), about 1 ms. The owner has accepted this one.
- **Direct, 2000 indexes of a `str` in one file:** about 1.8% more for each line, 4.3% with `-g`. The new `str2000` above is faster in total, so measure the exact shape first: `s += @cast<i32>(str0[u])` in a function with more parameters.
- **`silk cc -fsyntax-only`, a C array of 2000 or 8000 strings:** +1.7% to +2.0%.
- **Memory, one function with 2000 `switch` statements:** 1.3 to 2.9 MiB more.

## Run it

    python3 gen.py programs
    python3 measure.py BEFORE AFTER programs str1 field2000 fieldvar2000 mods
    mkdir ir && python3 ir.py 2000 ir      # then llvm-as-18 and llc-18 on each file

BEFORE and AFTER are trees of the two commits, each built with `tools/build-silk.sh`. Counting needs valgrind and takes about a minute.

## Do not change

- The place in the message must be right after every edit, also when only lines move.
- A check may be left out only where it cannot fail.
- `checksInPlace` is false for LLVM, and `ssa_llvm.silk` rejects `Operation.Check`, so a check for LLVM has to be lowered to blocks or get its own case there.
- The memory safety work (session "Silk reference safety holes", not on `main` yet) also changes `lower_ssa/silk_features.silk`, `backend/ssa_llvm.silk` and `backend/llvm_native.silk`, the first of them heavily. Keep changes there small and push them to `main` when ready; that work merges `main` before it lands.
