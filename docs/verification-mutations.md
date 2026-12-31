# Review of the 79 surviving edits

The first weekly sample at seed `171027` tried 235 compilable changes across
123 functions in 27 files. Contracts caught 156. Of the other 79, **30 now
produce at least one failed proof and three more prevent a successful proof**.
Native tests catch **12 more**. Thirty preserve the answer in the reviewed
domain. Four depend on I/O limits, observation, retries or reactor behavior
that these checks do not establish.

## How to read the evidence

Run from the repository root with a matching Linux compiler. The [validation
guide](verification-validation.md) describes how to build it and run the suite.

```sh
python3 tools/verify/mutate.py "$silk" --all --max 2 --seed 171027 --jobs 3 --list
python3 tools/verify/mutate.py "$silk" --only io/mock --max 2 --seed 171027 --jobs 2 --list
"$silk" test --root stdlib --stdlib stdlib --filter 'closing mock' stdlib/effects/tests.silk
"$silk" test --root stdlib --stdlib stdlib --filter 'tryRead bounds' stdlib/encoding/endian.silk
SILK_EXE="$silk" "$silk" test --root compiler/src --stdlib stdlib --filter 'ModuleCases stdRuntimeFibersAndIo' compiler/src/lang/tests/runtime.silk
```

Numbers below follow the order of the original surviving edits in
`mutate.log`. The first rerun on the same selection caught 188 and left 47,
with zero timeouts and two changes excluded because they did not compile.
A later change extracted `readSize` from `MockIo.readFd` to check the
remaining-byte calculation independently. Replaying edit 32 there gave the
additional failure. The helper also rejected edit 31. A fixed seed selects
from the current function bodies, so changing their shapes can change which
edits a subsequent campaign tries.

The 33 individual replays used private source copies with the default
library budget and the compiler budget of 30 million. **Failed** means at
least one obligation failed for that edit. **Unknown** means the clean proof
stopped succeeding but Silk could not establish a counterexample.
`mutate.py` counts both as caught. **Same** records a manual equivalence
assessment confined to the stated domain. **External** needs evidence
about effects or a target. **Test** records a demonstrated native regression.

## Collections and decoding

| Edits | Function and change | Result and reasoning |
|---|---|---|
| 1 | `hashmap.migrateEntries` drops the value copy | Failed. Growing from two to four slots must transfer the state, hash, key and value to the correct slot and leave the others empty. This proof covers one entry with a four-byte key and eight-byte value. |
| 2 | `resizeStorage` uses OR for capacity and a non-null state column | Same for a valid allocated table or zeroed empty header. A malformed header can differ. |
| 3 | `capacityFor` casts the constant 2 through `u32` | Same value. |
| 4 | `capacityFor` disables the early zero target | Failed. Rebuilding requires at least 70% occupancy including tombstones, checked with widened products. |
| 5–6 | `slice.upperBoundBy` disables or reverses the greater-than branch | Failed. For every sorted triple of unsigned 32-bit integers, the split equals the count of elements at most the key. This includes ties. The companion lower-bound property counts strictly smaller elements. |
| 7 | `endian_checked.tryReadU32Le` treats equality as past the end | Same. Equality already leaves zero bytes. |
| 8–9 | `endian_le.readU16Le` and `readU32Le` add instead of subtracting in their guard | Test. Reading a word one byte past the end of a slice must panic. |
| 10–11 | `readU32Le` starts at one, `readI16Le` changes the fallback return | Same. The copy overwrites all bytes and the fallback follows a fatal error. |
| 12–14 | `readI32Le` and `readI64Le` skip the bounds check, `writeU32Le` accepts offset zero in a short buffer | Test. Each access must panic when the slice is one byte short. |
| 15 | `protobuf.readVarint` skips the last overflow check | Failed. On a ten-byte success only one payload bit can remain in the last byte. |

The bounds test keeps enough backing storage for the word while passing a
shorter slice. All five edits, replayed one at a time on separate copies,
changed the expected panic into a normal return. The original passed.
The contracts still require valid offsets and cover only successful access.

## I/O

| Edits | Function and change | Result and reasoning |
|---|---|---|
| 16 | `BlockingIo.readFd` rejects descriptor zero | Unknown. An empty read on a nonnegative descriptor must succeed. The changed proof cannot resolve the memory read. |
| 17 | `readFd` narrows a successful count through `u32` | External. A return above 4 GiB would truncate. The Linux per-call limit excludes that witness. Check the count type and transfer limit on each target. |
| 18–19 | `BlockingIo.writeFd` changes which descriptors taint the test or disables retry on interruption | External. The byte count alone says nothing about observation or retry behavior. |
| 20–21 | Blocking stdout and stderr route to 2 and 3 | Test. The runtime fixture checks distinct markers on captured stdout and stderr. |
| 22 | `effects.writeAll` initializes the count to one | Same. A successful call overwrites it and failure exits immediately. |
| 23 | `evented.waitForFd` skips waking the Darwin reactor | External. The branch is absent on Linux. A cross-target proof of memory safety cannot establish that a waiting thread wakes. |
| 24 | `waitForFd` parks without a deadline for zero timeout | Same on current call paths. Both readiness wrappers handle zero before calling, and the other two callers pass −1. |
| 25–28 | Both evented implementations route stdout to 2 and stderr to 3 | Test. Both the evented object and its handle write distinct markers to each stream. |
| 29–30 | `MockIo.takeScriptedError` drops the error value or requires both wildcard and matching descriptor | Failed. A matching head event must be consumed and supply its error. |
| 31–32 | `MockIo.readFd` ignores the chunk limit or adds the position to the source length | Failed. `readSize` must fit the request, source remainder and any positive chunk limit. Addition fails with two source bytes, offset one, request three and no cap. |
| 33 | `MockIo.writeFd` ignores a cap of one | Unknown. The count must obey the original cap, but a call through the mutable mock prevents resolving the changed proof. |
| 34 | `MockIo.writeFd` requires a descriptor to be both negative and closed before refusing it | Failed. A successful write requires a nonnegative descriptor. |
| 35 | `MockIo.writeStdout` applies the cap on equality | Same. Reassigning the same length changes nothing. |
| 36 | `MockIo.writeStdout` checks whether stderr is closed | Test. Closing stdout must reject its writes and leave stderr working. The new test failed with this edit and passed on the original. An unbounded hash-table probe in a postcondition exceeded the loop limit. |
| 37 | `MockIo.writeStderr` looks for a scripted error on descriptor 3 | Failed. A matching head event for descriptor 2 must win. |
| 38 | `MockIo.writeStderr` ignores its chunk limit | Unknown for the same reason as edit 33. |

The runtime test passed on Direct and LLVM. In six separate Direct builds
each changed destination broke the stream comparison even though all six
programs exited successfully. These checks run on Linux.

The new `io/mock` sample also selected two different changes that remain
unnoticed by the contracts. One suppresses the actual copy and one subtracts
the byte count from the read position. The native `hello-mock-io` scenario in
`compiler/src/lang/tests/runtime.silk` exercises chunked reads and compares
the delivered content. Proving those properties needs a description of the
source bytes and cursor stored in the descriptor maps.

## Numbers, byte searches and text

| Edits | Function and change | Result and reasoning |
|---|---|---|
| 39, 41–42 | `clz32`, `ctz32`, `clz64` remove explicit zero handling | Same under Silk's bit-count semantics. The count of zeros for zero is the full width. |
| 40 | `ctz32` uses a 16-bit intermediate | Same. The count fits. |
| 43–46 | Checked unsigned subtraction and multiplication and signed addition and subtraction start the output at one | Same. The overflow operation supplies the successful value and the error path discards it. |
| 47–48 | `simd.bytes.window` initializes the word to one, `lastWord` widens a byte through `u32` | Same. The first word is fully overwritten and the cast preserves the byte. |
| 49–50 | `lastWord` reverses the shift adjustment, `marks` combines masks with OR | Failed. A tail hit must be found and a returned index must identify a matching byte. |
| 51 | `marks` casts the byte through `u32` | Same widening. |
| 52 | `findEither` counts leading instead of trailing zeros | Failed. A low-address hit cannot be skipped. |
| 53–54 | `rfindByte` reverses the scalar equality or skips a whole-word hit | Failed. A reverse match must exist at or after any matching byte and name a matching byte. |
| 55 | `firstNonAscii` leaves exactly 32 bytes for the shorter loop | Same. Four eight-byte steps inspect those bytes in order. |
| 56 | `firstNonAscii` suppresses a non-ASCII tail hit | Failed. Every non-ASCII byte bounds the first hit. |
| 57–58 | `swar.eqByteExact` and `inAsciiRange` use extra 32-bit casts | Same for a byte and the documented ASCII bounds. |
| 59 | `text.findByte` excludes the starting index | Failed. A matching first byte in a nine-byte remainder must be returned. |
| 60–61 | `isWsScalar` intersects the two whitespace classes or accepts byte 31 instead of space | Failed. The scalar predicate must agree with the explicit ASCII set. |
| 62 | `isIdentScalar` folds case using AND | Failed. Compare to separate upper- and lowercase ranges plus digits, underscore and optional dollar. |
| 63–64 | Horizontal whitespace inverts the mask check, full whitespace drops it | Failed. The scan must stop at a non-whitespace byte or the end and cannot pass a known stop in the bounded proof. |
| 65–67 | `scanStringLiteral` drops all stops or both line endings, `scanLineComment` loses line endings | Failed. A quote where applicable, backslash, LF or CR must bound the scan. |
| 68 | `utf8.decode` casts a byte through `u16` | Same widening. |

The nine-byte checks cover a full word and a scalar tail. They exercise both
paths and the transition. They leave open whether an earlier match can be
skipped in a longer input. The scanner postconditions about the byte at the
returned offset apply to arbitrary lengths. The five scanner proofs that exceeded the default
budget on Windows and wasm64 now pass after separating the incoming
private copy from the data it points to. See the [measurements](verification-roadmap.md#budget-measurements).

## Compiler

| Edits | Function and change | Result and reasoning |
|---|---|---|
| 69–70 | `fitsB26` and `fitsImm19` extend the negative limit by one | Same. The additional displacement fails four-byte alignment. |
| 71 | `patchTbz14` narrows the target through `i32` | Same. Only displacement bits 2 through 15 enter the instruction. |
| 72–73 | `patchAdrp21Pages` narrows the word to 32 bits, `runLength` narrows the population count | Same. The word is already 32 bits and the count is at most 64. |
| 74 | `encodeLogicalImm` chooses the inverse run on the wrong low bit | Failed. A one-bit mask must encode. Checking only returned encodings missed an incorrect refusal. |
| 75 | `encodeLogicalImm` skips the early zero and all-ones rejection for 32-bit values | Same under the verifier's bit operations. The final empty or full run check also rejects these values. Keep the early exit to avoid a word-width shift. |
| 76 | `floatHolds` keeps extra upper bits in the left single-precision operand | Failed. The single-precision ordering reference now takes the sign from bit 31 independently of higher bits, and both inputs can have arbitrary high bits. |
| 77 | `narrowDouble` drops the early very-small-number exit | Same for binary16 and binary32. The later shift limit returns the sign before the shift executes. |
| 78–79 | `isAddressLoad` drops the opcode and ModRM checks or rejects only when both fail | Failed. The reference decodes the opcode, mode and base separately and checks the displacement extent and any prefix. |

## Remaining work

1. **I/O effects.** Check target transfer limits, retry after interruption
   and observation separately. Exercise a live reactor on Darwin before
   drawing any conclusion about wakeups.
2. **Unbounded properties.** Work from the bounded byte and collection cases
   toward arbitrary lengths, repeated collisions, and comparator assumptions.
   A body with a loop in a contract expression still has to fit the verifier's
   unrolling limit. Keep undecided proofs visible in the meantime.
