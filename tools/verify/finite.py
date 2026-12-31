"""Check complete two-byte domains against Python and a native Silk run.

Each pair computes one byte in two ways. For each spelling there is a true and
a false law. Requiring both answers also catches a verifier that gives up on
all inputs. Run via campaign.py, which keeps the generated program and logs.
"""
from collections.abc import Callable
from dataclasses import dataclass
from itertools import product
from pathlib import Path
import re
import shutil
import subprocess

import common


@dataclass(frozen=True)
class Pair:
    name: str
    bodies: tuple[str, str]
    laws: tuple[str, str]
    value: Callable[[int, int], int]
    holds: Callable[[int, int, int], tuple[bool, bool]]


PAIRS = [
    Pair('bits', ('return x ^ y', 'return @cast<u8>((x | y) & ~(x & y))'),
         ('(result & x & y) == 0', '(result & x) == x'),
         lambda x, y: x ^ y, lambda x, y, v: (v & x & y == 0, v & x == x)),
    Pair('signed', ('return @cast<i8>(x) < @cast<i8>(y) ? x : y',
                    'if ((x ^ 128) < (y ^ 128)) { return x }\n  return y'),
         ('(result ^ 128) <= (x ^ 128)', 'result <= x'),
         lambda x, y: min((x, y), key=lambda b: b if b < 128 else b - 256),
         lambda x, y, v: ((v ^ 128) <= (x ^ 128), v <= x)),
    Pair('wrap', ('return @cast<u8>(x + y)', 'return @cast<u8>(y - (0u32 - x))'),
         ('result >= x || y > 255u32 - x', 'result >= x || y > 256u32 - x'),
         lambda x, y: (x + y) % 256, lambda x, y, v: (v >= x or x + y >= 256, v >= x or x + y > 256)),
    Pair('index', ('const a: [2]u8 = { x, y }\n  return a[y & 1]', 'return (y & 1) == 1 ? y : x'),
         ('result == x || (result & 1) == 1', 'result == x || (result & 1) == 0'),
         lambda x, y: (x, y)[y % 2], lambda x, y, v: (v == x or v % 2 == 1, v == x or v % 2 == 0)),
]


def corpus(folder):
    """Compile one shared probe. Each row of its output holds (result, predicate) for every contract."""
    functions, calls, cases = [], [], {}
    for pair, form, law in product(PAIRS, range(2), range(2)):
        name = f'{pair.name}{form}{law}'
        cases[name] = pair, law
        functions.append(f'''fn {name}(x: u8, y: u8) -> u8 ensures {{ {pair.laws[law]} }} {{
  {pair.bodies[form]}
}}
''')
        calls.append(f'''    {{
      const result = {name}(x, y)
      _ = unsafe {{ putchar(@cast<i32>(result)) }}
      _ = unsafe {{ putchar(({pair.laws[law]}) ? 1 : 0) }}
    }}
''')
    source = folder / 'finite.silk'
    write_probe(source, functions, calls)
    return source, cases


def write_probe(source, functions, calls):
    source.write_text(''.join(functions) + '''extern fn putchar(c: i32) -> i32
fn main() -> i32 {
  for (var n = 0u32; n < 65536; n++) {
    const x = @cast<u8>(n >> 8)
    const y = @cast<u8>(n)
''' + ''.join(calls) + '''  }
  return 0
}
''')


def oracle(cases):
    expected = bytearray()
    for x, y in product(range(256), repeat=2):
        for pair in PAIRS:
            v = pair.value(x, y)
            good, bad = pair.holds(x, y, v)
            expected.extend((v, good, v, bad) * 2)
    stride = 2 * len(cases)
    answers = {}
    for i, name in enumerate(cases):
        refuted = expected[2*i+1::stride].count(0)
        if bool(refuted) != bool(cases[name][1]):
            raise ValueError(f'bad reference law for {name}')
        answers[name] = 'failed' if refuted else 'proved'
    return expected, answers


def execute(silk, source, level, cases, expected):
    exe = str(Path(common.TEMP) / ('probe' + level))
    build = common.build(silk, str(source), exe, level)
    if build.code:
        raise ValueError(f'cannot build probe ({build.code}): {build.text}')
    ran = subprocess.run([exe], capture_output=True, timeout=30, env=common.ENV)
    if ran.returncode or len(ran.stdout) != len(expected):
        raise ValueError(f'probe exit {ran.returncode}, {len(ran.stdout)} of {len(expected)} bytes: {ran.stderr[:300]}')
    if ran.stdout != expected:
        at = next(i for i, b in enumerate(ran.stdout) if b != expected[i])
        row, cell = divmod(at, 2 * len(cases))
        raise ValueError(f'{level} {list(cases)[cell//2]} at {divmod(row, 256)}, byte {cell%2}: '
                         f'native {ran.stdout[at]}, Python {expected[at]}')


def verify(silk, source, flags, log, answers, expected):
    result = common.verify(silk, str(source), *flags)
    log.write_text(result.text)
    rows = common.outcomes(result.text)
    actual = {n.split('.')[-1]: outcome for outcome, n in rows}
    if result.code != 1 or len(rows) != len(answers) or actual.keys() != answers.keys():
        raise ValueError(f'incomplete finite check, exit {result.code}, {rows}. See {log}')
    witnesses = dict(re.findall(rf'error: this `ensures` does not hold\n  in the contract of `{re.escape(source.stem)}\.(\w+)`'
                                r'\n  with ([^\n]*)', result.text))
    if re.search(r' [1-9]\d* rejected this run$', result.text, re.M):
        raise ValueError(f'SAT certificate rejected, see {log}')
    failures = {}
    for i, (name, wanted) in enumerate(answers.items()):
        if actual[name] != wanted:
            failures[name] = f'{actual[name]}, expected {wanted}'
        elif wanted == 'failed':
            args = witnesses.get(name, '')
            match = re.fullmatch(r'x = (\d+), y = (\d+)', args)
            if not match or max(map(int, match.groups())) > 255:
                failures[name] = 'absent or malformed counterexample'
                continue
            row = 256 * int(match[1]) + int(match[2])
            if expected[2 * (row * len(answers) + i) + 1]:
                failures[name] = f'counterexample {args} keeps the contract'
    return failures


# Build each fault on a private copy. It must produce the specific false proof,
# rather than merely fail the build, crash or leave a question unanswered.
FAULTS = [
    ('bits01', '.Xor => { return terms.xor(x, y) }', '.Xor => { return terms.or(x, y) }'),
    ('signed01', '.Slt => { return terms.slt(x, y) }', '.Slt => { return terms.ult(x, y) }'),
]


def inject(silk, case, module, original, fault):
    """Change a single site on a private copy, restoring it before testing another fault."""
    root = Path(common.TEMP) / 'src'
    if not root.exists():
        shutil.copytree(Path(common.REPO) / 'compiler/src', root)
    path = root / f'lang/verify/{module}.silk'
    clean = path.read_text()
    if clean.count(original) != 1:
        raise ValueError(f'update the {case} fault, source changed')
    mutant = str(Path(common.TEMP) / case)
    try:
        path.write_text(clean.replace(original, fault))
        built = common.build(silk, str(root / 'main.silk'), mutant, '--backend=direct', '-O0', root=str(root))
    finally:
        path.write_text(clean)
    if built.code:
        raise ValueError(f'fault {case} did not build: {built.text}')
    return mutant


def check_faults(silk, folder, source, answers, expected):
    for case, original, fault in FAULTS:
        mutant = inject(silk, case, 'arithmetic', original, fault)
        failures = verify(mutant, source, ['-O0', '-j', '1'], folder / f'fault-{case}.log', answers, expected)
        if failures.get(case) != 'proved, expected failed':
            raise ValueError(f'fault {case} did not trigger the intended false proof: {failures}')
        print(f'Caught injected fault in {case}: {original} -> {fault}', flush=True)


def check(silk, folder, faults=False):
    source, cases = corpus(folder)
    expected, answers = oracle(cases)
    for level, jobs in [('-O0', '1'), ('-O2', '4')]:
        execute(silk, source, level, cases, expected)
        failures = verify(silk, source, [level, '-j', jobs], folder / f'finite{level}.log', answers, expected)
        if failures:
            raise ValueError(f'{level} disagrees with exhaustive execution: {failures}')
    if faults:
        check_faults(silk, folder, source, answers, expected)
    return f'{len(cases)} contracts × 65536 inputs × 2 builds, {len(PAIRS)} equivalent pairs'
