#!/usr/bin/env python3
"""Compare the entire set of failing inputs in a solver question with native execution.

    tools/verify/check_translation.py path/to/silk [--faults] [--out DIR]

Each bounded arithmetic, array, byte or callback example has a true bound, one that misses the maximum
and one that misses more values. Python checks the native result and verdict
on all byte pairs. Z3 compares the SMT query with the set of violating pairs.
The same verdict and even a valid witness can hide a mistranslated query.
--faults builds five private variants to test reasoning, translation, obligations, postconditions and branch destinations.
Needs Z3 for Python. Run from the repository root.
"""
import argparse
from dataclasses import dataclass
from itertools import product
from pathlib import Path
import re
import sys
from typing import Callable

import common
import finite
from compare_z3 import ask, questions_of, z3


@dataclass(frozen=True)
class Example:
    name: str
    requires: str
    expression: str
    limit: int
    legal: Callable
    value: Callable
    setup: str = ''
    safety_queries: int = 0


# '&' operates on ordinary booleans in the native reference and on predicates
# over zero-extended bytes in the precondition check.
EXAMPLES = [
    Example('gap', 'x < 220 && y >= 7 && y < x', 'x - y', 212,
            lambda x, y: (x < 220) & (y >= 7) & (y < x), lambda x, y: x - y),
    Example('affine', 'x < 31 && y < 51', '2u32 * x + 3u32 * y', 210,
            lambda x, y: (x < 31) & (y < 51), lambda x, y: 2*x + 3*y),
    Example('quotient', 'x < 251 && 3 <= y', 'x / y', 83,
            lambda x, y: (x < 251) & (y >= 3), lambda x, y: x // y, safety_queries=1),
    Example('rest', 'x < 251 && y <= 11 && y > 0', 'x % y', 10,
            lambda x, y: (x < 251) & (y <= 11) & (y > 0), lambda x, y: x % y),
]


# Spell out each possible result independently of symbolic indexing, merged
# stores and callback selection.
ARRAYS = [
    Example('merged', 'x < 64 && y < 4', 'pair[y & 1]', 65,
            lambda x, y: (x < 64) & (y < 4), lambda x, y: (0, x ^ 1, x + 2, x)[y],
            'var pair: [2]u8 = { y, x }\n'
            '  if ((y & 2) != 0) { pair[0] = @cast<u8>(x + y) }\n'
            '  else { pair[1] = @cast<u8>(x ^ y) }\n  '),
    Example('indexed', 'x < 64 && y < 4', 'pair[(y >> 1) & 1]', 66,
            lambda x, y: (x < 64) & (y < 4), lambda x, y: (x, x, 2, x + 3)[y],
            'var pair: [2]u8 = { x, y }\n  pair[y & 1] = @cast<u8>(x + y)\n  '),
    # Patch one byte, read a selected byte and give the two assembled bytes different weights.
    Example('patched', 'x < 29 && y < 4', 'picked + @cast<u8>(word) + 2 * @cast<u8>(word >> 8)', 89,
            lambda x, y: (x < 29) & (y < 4), lambda x, y: (2*x + 2, 2*x + 2, 3*x + 5, x + 9)[y],
            'var word = @cast<u16>(x) | (@cast<u16>(x + 1) << 8)\n'
            '  var picked = 0u8\n  unsafe {\n    const bytes = @cast<*u8>(&mut word)\n'
            '    bytes[y & 1] = y\n    picked = bytes[(y >> 1) & 1]\n  }\n  '),
    # A source change after the copy cannot affect its snapshot. The selected
    # byte may fall outside the copied range and retain its previous value.
    Example('copied', 'x < 60 && y < 8', 'dest[1 + (y & 3)] + dest[2] - x', 62,
            lambda x, y: (x < 60) & (y < 8), lambda x, y: (x + 1, x + 2, 7, 6, x + 1, x + 2, x + 3, 6)[y],
            'var original: [5]u8 = { 0, x, @cast<u8>(x + 1), @cast<u8>(x + 2), @cast<u8>(x + 3) }\n'
            '  var dest: [5]u8 = { 9, 8, 7, 6, 5 }\n'
            '  unsafe {\n'
            '    _ = @memcpy(@cast<*void>(&mut dest[1]), @cast<*const void>(&original[1]), 2usize + ((y >> 2) & 1))\n'
            '  }\n  original[2] = 255\n  '),
    # Both the return value and the write through a reference depend on the chosen callback.
    Example('dispatch', 'x < 64 && y < 2', 'updated + extra', 65,
            lambda x, y: (x < 64) & (y < 2),
            lambda x, y: ((x ^ 3) + 1, 65 - x)[y],
            'var table: [2]*fn(&mut u8) -> u8 = { &toggle, &reverse }\n'
            '  const ops = table[..]\n  var updated = x\n  const extra = ops[y](&mut updated)\n  ', safety_queries=5),
]

CALLBACKS = """fn toggle(v: &mut u8) -> u8 {
  *v = *v ^ 3
  return 1
}
fn reverse(v: &mut u8) -> u8 {
  *v = @cast<u8>(63 - *v)
  return 2
}
"""


def probe(source, cases=EXAMPLES, helpers=''):
    """Share one native run. Inactive rows emit (0, 2) without calling the function."""
    functions, calls, examples, answers = [helpers], [], {}, {}
    for example in cases:
        for i, delta in enumerate([1, 0, -3]):
            name = example.name + str(i)
            examples[name] = example
            answers[name] = 'failed' if i else 'proved'
            bound = example.limit + delta
            functions.append(f'''fn {name}(x: u8, y: u8) -> u8
  requires {{ {example.requires} }}
  ensures {{ result < {bound} }}
{{
  {example.setup}return @cast<u8>({example.expression})
}}
''')
            calls.append(f'''    {{
      const active = {example.requires}
      const result = active ? {name}(x, y) : 0u8
      _ = unsafe {{ putchar(@cast<i32>(result)) }}
      _ = unsafe {{ putchar(!active ? 2 : result < {bound} ? 1 : 0) }}
    }}
''')
    finite.write_probe(source, functions, calls)
    table = bytearray()
    for x, y in product(range(256), repeat=2):
        for example in cases:
            if not example.legal(x, y):
                table.extend((0, 2, 0, 2, 0, 2))
                continue
            value = example.value(x, y)
            m = example.limit
            table.extend((value, value <= m, value, value < m, value, value < m - 3))
    broken = {}
    for i, (name, wanted) in enumerate(answers.items()):
        bits = table[2*i+1::2*len(answers)]
        broken[name] = [n for n, bit in enumerate(bits) if not bit]
        if bool(broken[name]) != (wanted == 'failed'):
            raise ValueError(f'invalid reference for {name}')
    return examples, answers, table, broken


def difference(text, expected, *, fallback=False):
    """Find an input belonging to exactly one set. Only UNSAT establishes equality."""
    variables = re.findall(r'^\(declare-const (t\d+) \(_ BitVec 8\)\)$', text, re.M)
    # In dispatch the symbolic read can introduce a fallback function pointer.
    # Leave it free so *every* value must give the same answer on the legal inputs.
    pointers = re.findall(r'^\(declare-const t\d+ \(_ BitVec 64\)\)$', text, re.M)
    if len(variables) != 2 or len(pointers) != int(fallback) or text.count('(declare-const') != 2 + len(pointers):
        raise ValueError(f'expected x and y in order, got {variables}')
    x, y = (z3.BitVec(name, 8) for name in variables)
    solver = z3.SolverFor('QF_BV')
    solver.set('timeout', 5000)
    solver.from_string(text)
    formula = z3.And(*solver.assertions())
    solver.reset()
    solver.add(z3.Xor(formula, expected(x, y)))
    status = solver.check()
    if status == z3.unsat:
        return None
    if status != z3.sat:
        raise ValueError(f'independent solver left an equivalence open: {solver.reason_unknown()}')
    model = solver.model()
    return tuple(model.eval(v, model_completion=True).as_long() for v in (x, y))


def inspect(scripts, examples, broken):
    """Separate errors in translation from wrong answers to correctly translated queries."""
    changes, wrong = {}, []
    for name, example in examples.items():
        script = (scripts / f'translation.{name}.smt2').read_text()
        queries = questions_of({name: script})
        # The precondition comes first, then the safety checks and the postcondition.
        post = 1 + example.safety_queries
        dispatch = example.name == 'dispatch'
        if len(queries) <= post or queries[0][3] != 'sat':
            raise ValueError(f'{name} lacks the expected queries')
        point = difference(queries[0][2], lambda x, y: example.legal(z3.ZeroExt(1, x), z3.ZeroExt(1, y)))
        if point:
            raise ValueError(f'{name} precondition differs at {point}')
        for i, (_, _, text, answer) in enumerate(queries[1:post], 1):
            # No legal input reaches a division trap, an invalid index or an unknown callback.
            if answer != 'unsat' or difference(text, lambda x, y: False, fallback=dispatch and i > 1):
                raise ValueError(f'{name} invalid safety check {i}')
        _, _, text, answer = queries[post]
        rows = broken[name]
        point = difference(text, lambda x, y: z3.Or(*[z3.Concat(x, y) == n for n in rows]), fallback=dispatch)
        if point:
            changes[name] = point
        if answer != ('sat' if rows else 'unsat'):
            wrong.append(name)
    return changes, wrong


def comparison_checks(folder, names, expected, kind='integer'):
    # The check has no path assumptions. An erroneous translation should
    # have a witness even if the original contracts all kept their verdicts.
    for name in names:
        script = (folder / f'translation.{name}.smt2').read_text()
        questions = [q for q in questions_of({name: script}) if q[2].startswith(f'; {kind} comparison\n')]
        if len(questions) != 1 or questions[0][3] != expected or ask((questions[0][2], 5000))[0] != expected:
            raise ValueError(f'{name}: expected one independently confirmed {expected} {kind} comparison')


def proof_checks(folder, answers):
    proposed = [n for n in answers if answers[n] == 'proved']
    comparison_checks(folder, proposed, 'unsat', 'obligation')
    for name in proposed:
        script = (folder / f'translation.{name}.smt2').read_text()
        queries = [q for q in questions_of({name: script}) if q[2].startswith('; reachability\n')]
        if len(queries) != 1 or queries[0][3] != 'sat' or ask((queries[0][2], 5000))[0] != 'sat':
            raise ValueError(f'{name}: expected one independently confirmed reachability model')


def replay(compiler, source, stage, answers, table, wrong):
    log = source.parent / f'{stage}-replay.log'
    flags = ['-O0', '-j', '1', '--check-solver', '--budget', '8000000']
    if stage == 'clean':
        flags.extend(['--smt-out', str(source.parent / 'integers')])
    failures = finite.verify(compiler, source, flags, log, answers, table)
    if stage == 'clean':
        comparison_checks(source.parent / 'integers', answers, 'unsat')
        comparison_checks(source.parent / 'integers', answers, 'unsat', 'branch')
        proof_checks(source.parent / 'integers', answers)
    text = log.read_text()
    count = re.search(r'^([1-9]\d*) original solver refutations checked, 0 incomplete, (\d+) disagreements$', text, re.M)
    rejected = re.findall(r'error: `translation\.(\w+)` has a solver disagreement', text)
    integers = re.search(r'^([1-9]\d*) integer operations confirmed, 0 unconfirmed$', text, re.M)
    if (not integers or not count or int(count[2]) < len(wrong) or set(rejected) != set(wrong)
            or failures != {name: 'unknown, expected failed' for name in wrong}):
        raise ValueError(f'unexpected replay result {failures}, see {log}')
    print(f'{stage}: {integers[1]} integer operations, {count[1]} original refutations checked, disagreements in {rejected}', flush=True)
    if not wrong:
        return
    # Seed the ordinary caches with the known incorrect verdict. A checked
    # run must recompute both with and without per-contract timings.
    command = [compiler, 'verify', '--stdlib', common.STDLIB, '--root', str(source.parent),
               '-O0', '-j', '1', '--filter', 'gap1', str(source)]
    seed = common.start(command)
    if seed.code or '1 proved' not in seed.text:
        raise ValueError(f'could not seed ordinary proof cache: {seed.text}')
    for flags in ([], ['--timings']):
        result = common.start([*command, '--check-solver', *flags])
        if result.code != 3 or 'solver disagreement' not in result.text or '1 unknown' not in result.text:
            raise ValueError(f'checked verification reused an ordinary proof: {result.text}')


def check_arrays(silk, folder):
    # Keep the arithmetic suite's zero-SAT gate. These memory cases use
    # SAT even for the ordinary proof and for shrinking witnesses.
    folder.mkdir()
    source = folder / 'translation.silk'
    examples, answers, table, broken = probe(source, ARRAYS, CALLBACKS)
    finite.execute(silk, source, '-O0', examples, table)
    scripts = folder / 'questions'
    log = folder / 'arrays.log'
    flags = ['-O0', '-j', '1', '--check-solver', '--smt-out', str(scripts)]
    failures = finite.verify(silk, source, flags, log, answers, table)
    changes, wrong = inspect(scripts, examples, broken)
    complete = re.search(r'^[1-9]\d* original solver refutations checked, 0 incomplete, 0 disagreements$', log.read_text(), re.M)
    if failures or changes or wrong or not complete:
        raise ValueError(f'array translation differs: {failures}, {changes}, {wrong}, see {log}')
    comparison_checks(scripts, answers, 'unsat')
    comparison_checks(scripts, answers, 'unsat', 'branch')
    comparison_checks(scripts, answers, 'unsat', 'memory')
    proof_checks(scripts, answers)
    if not re.search(r'^[1-9]\d* branch comparisons confirmed, 0 unconfirmed$', log.read_text(), re.M):
        raise ValueError(f'incomplete branch evidence, see {log}')
    count = sum(map(len, broken.values()))
    print(f'arrays: {len(examples)} contracts, {count} violating rows', flush=True)
    return len(examples), count


def check_omissions(silk, folder):
    folder.mkdir()
    source = folder / 'translation.silk'
    source.write_text("""fn indexed(x: u8) -> u8 requires { x < 2 } ensures { result == 1 } {
  const item: [1]u8 = { 1 }
  return item[x]
}
fn choose(x: u8) -> u8 requires { x < 2 } ensures { result == 1 } {
  if (x == 0) { return 1 }
  return 0
}
""")
    clean = common.verify(silk, str(source), '-O0', '--check-solver')
    (folder / 'clean.log').write_text(clean.text)
    if (clean.code != 1 or '2 contracts: 2 failed' not in clean.text or clean.text.count('with x = 1') != 2
            or 'this index is out of bounds' not in clean.text or 'this `ensures` does not hold' not in clean.text):
        raise ValueError(f'expected the index and postcondition to fail at one: {clean.text}')

    # A bound is recorded but never discharged. The postcondition holds
    # whenever the index is valid, so the marker alone cannot detect this.
    reason = 'disagrees with its recorded obligations'
    compiler = finite.inject(silk, 'skip', 'contract',
                             'for (var i = 0usize; i < count; i++) { try self.discharge(&mut report, i) }',
                             'for (var i = 1usize; i < count; i++) { try self.discharge(&mut report, i) }')
    withhold(compiler, source, folder, 'indexed', 'skipped', 'obligation', reason)

    # Here the postcondition never gets into the list in the first place.
    compiler = finite.inject(silk, 'drop', 'exec', 'return self.demand(.Ensures, place, flag)', 'return .Ok(true)')
    withhold(compiler, source, folder, 'choose', 'dropped', 'obligation', reason)

    # The predicates still partition the inputs but the second edge leads to the wrong block.
    compiler = finite.inject(silk, 'edge', 'exec',
                             'self.send(frame, @cast<u32>(edges[1].block), at, 1)',
                             'self.send(frame, @cast<u32>(edges[0].block), at, 1)')
    withhold(compiler, source, folder, 'choose', 'misrouted', 'branch', 'disagrees with the reference path')


def withhold(compiler, source, folder, name, stage, kind, reason):
    args = ['-O0', '--filter', name]
    ordinary = common.verify(compiler, str(source), *args)
    (folder / f'{stage}.log').write_text(ordinary.text)
    if ordinary.code != 0 or '1 contract: 1 proved' not in ordinary.text:
        raise ValueError(f'{stage} did not change {name}: {ordinary.text}')
    scripts = folder / stage
    checked = common.verify(compiler, str(source), *args, '--check-solver', '--smt-out', str(scripts))
    (folder / f'{stage}-replay.log').write_text(checked.text)
    if checked.code != 3 or '1 contract: 1 unknown' not in checked.text or reason not in checked.text:
        raise ValueError(f'expected a {kind} discrepancy: {checked.text}')
    comparison_checks(scripts, [name], 'sat', kind)


def check(silk, folder, faults):
    source = folder / 'translation.silk'
    examples, answers, table, broken = probe(source)
    finite.execute(silk, source, '-O0', examples, table)
    stages = ['clean', 'word', 'translation'] if faults else ['clean']
    for stage in stages:
        compiler = silk
        if stage == 'word':
            compiler = finite.inject(silk, stage, 'reason', 'const most = y.offset - x.offset - gap',
                                     'const most = y.offset - x.offset - gap - gap')
        elif stage == 'translation':
            compiler = finite.inject(silk, stage, 'arithmetic', 'return terms.sub(x, y)',
                                     'const one = try terms.wide(w, 1)\n'
                                     '      const odd = try terms.or(y, one)\n      return terms.sub(x, odd)')
        scripts = folder / stage
        log = folder / f'{stage}.log'
        failures = finite.verify(compiler, source, ['-O0', '-j', '1', '--smt-out', str(scripts)], log, answers, table)
        if stage == 'clean' and not re.search(r'^0 SAT refutations checked, 0 rejected this run$', log.read_text(), re.M):
            raise ValueError('expected the true bounds to be proved before SAT refutation')
        changes, wrong = inspect(scripts, examples, broken)
        print(f'{stage}: changed input sets {changes}, wrong query answers {wrong}, verdict errors {failures}', flush=True)
        if stage == 'word':
            if (changes or 'gap1' not in wrong or set(wrong) != failures.keys()
                    or any(value != 'proved, expected failed' for value in failures.values())):
                raise ValueError('the word fault must falsely prove gap1 with the correct translation')
        elif stage == 'translation':
            if changes.keys() != {'gap2'} or wrong or failures:
                raise ValueError('the translation fault must change gap2 while preserving all verdicts and valid witnesses')
            # All three gaps use subtraction. Even the true bound must be
            # withheld when the mistranslation preserves its truth value.
            comparisons = folder / 'integer-fault'
            result = common.verify(compiler, str(source), '-O0', '--check-solver', '--filter', 'gap',
                                   '--smt-out', str(comparisons))
            comparison_checks(comparisons, ['gap0', 'gap1', 'gap2'], 'sat')
            (folder / 'translation-replay.log').write_text(result.text)
            rejected = re.findall(r'error: `translation\.(gap\d)` disagrees with the reference integer operations', result.text)
            if (result.code != 3 or sorted(rejected) != ['gap0', 'gap1', 'gap2']
                    or '3 contracts: 3 unknown' not in result.text):
                raise ValueError(f'unchecked subtraction in the translated contract: {result.text}')
        elif changes or wrong or failures:
            raise ValueError('solver query or answer differs from exhaustive execution')
        if stage in ('clean', 'word'):
            replay(compiler, source, stage, answers, table, wrong)
    if faults:
        check_omissions(silk, folder / 'omissions')
    added, rows = check_arrays(silk, folder / 'arrays')
    count = sum(map(len, broken.values())) + rows
    print(f'check_translation: {len(examples) + added} contracts, 65536 inputs each, {count} violating rows, '
          f'{len(stages) - 1 + 3 * int(faults)} injected faults caught')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('silk')
    parser.add_argument('--out', type=Path, default=Path(common.TEMP) / 'translation-check')
    parser.add_argument('--faults', action='store_true')
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    if any(args.out.iterdir()):
        parser.error('use a new or empty --out directory')
    check(args.silk, args.out, args.faults)


if __name__ == '__main__':
    sys.exit(main())
