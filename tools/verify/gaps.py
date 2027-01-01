#!/usr/bin/env python3
"""Runs one small program for each open gap of `silk verify` and the borrow checker, and says what is no longer so.

    tools/verify/gaps.py path/to/silk [-j JOBS] [--verify-only] [--only TEXT] [--list | --write]

The programs are in gaps/, a few long ones are made by MADE below. The first line of each says what is wrong. The table
gaps/expected.tsv has a line for each question:

    file   the program. The prefix is the kind: borrow_ (a hole of the borrow checker), proof_ (proved, but false),
           crash_ (the compiler crashes or does not end), refused_ (correct code is refused), prove_ (true, but not
           proved), feature_ (something is missing), slow_. A name on _ok or _bad is a correct or a wrong twin.
    ask    build, run (build, then run under valgrind), verify, repeat (verify until two answers differ, 60 times at
           most) or says TEXT (does the output of verify have this text?). After it an optional limit of processor
           time, such as 1s, and options for silk.
    today  the answer of the compiler that the table was written with
    right  the answer that it should give. a/b: one of the two. open: not proved, that is failed, unknown or
           conditional. any: it does not matter. `refused` allows every error code.
    gap    the name of the gap

An answer is one of: ok, runs N (exit status or minus the signal), hole (valgrind saw a bad access), refused CODES,
crash, too long, or for each contract its name and outcome. `silent` means that verify said nothing about it.

Prints a line for each answer that changed: `closed` (now right), `BROKEN` (was right and is not any more), or
`changed` (neither), and at the end the number of lines that are still open. Lines that are right today are twins, and
matter as much as the gaps: a change that closes a hole must not refuse them. --list prints the table and runs nothing,
--write stores the new answers. Exit status 1 if something is BROKEN, 2 for a wrong call, else 0.

Only run rows need valgrind. Use --verify-only for the verifier suite. The standard library defaults to this
checkout and can be overridden with STDLIB. It takes about 30 seconds of processor time.
"""
import argparse, collections, concurrent.futures, os, re, shlex, shutil, sys
import common

FOLDER = os.path.join(common.HERE, 'gaps')
TABLE = os.path.join(FOLDER, 'expected.tsv')
MAIN = 'fn main() -> i32 { return 0 }\n'
SECONDS = 20  # of processor time, where the table names no limit


def nested(count, before, after, start='fn main() -> i32 { ', inside='', end=' return 0 }\n'):
    return start + before * count + inside + after * count + end


def nested_ifs(count):
    return nested(count, 'if (x != 5) { ', '}', 'fn f(x: u32) -> u32 ensures { result == 0 } { ') + MAIN


def long_sum(count):
    return nested(count, 'x + ', '', 'fn f(x: u32) -> u32 ensures { true } { return ', 'x', ' }\n') + MAIN


def nested_loops(count):
    turn = 'while (x < n) invariant { x <= n } decreases { n - x } { x += 1\n'
    return nested(count, turn, '}', 'fn f(n: u32) ensures { true } { var x = 0u32\n', end=' }\n')


def nested_match(count):
    return nested(count, 'match x { 0 => ', ', _ => 1 }', 'fn main() -> i32 { const x = 0\n return ', '0', ' }\n')


def wrapped(count, drop):
    return ('struct Wrap<T> { v: T }\n' + drop + 'fn wrap<T>(v: T) -> Wrap<T> { return { v } }\n'
            + nested(count, 'wrap(', ')', 'fn go(f: fn() -> i32) { const x = ', 'f', ' }\n') + MAIN)


def record_chain(count):
    one = ("struct T{0}<'a> {{ m: Mutex<&'a i32>, next: Option<Heap<T{1}<'a>>> }}\nfn use{0}(t: &mut T{0}) {{}}\n"
           'fn twice{0}(t: &mut T{0}) {{\n  use{0}(t)\n  use{0}(t)\n}}\n')
    return ("import std.sync.locks { Mutex }\nstruct T0<'a> { m: Mutex<&'a i32> }\n"
            + ''.join(one.format(i, i - 1) for i in range(1, count)) + MAIN)


def closure_tree(depth):
    pairs = ''.join('type P%d = Pair<P%d, P%d>\n' % (i, i - 1, i - 1) for i in range(1, depth + 1))
    return ('struct Pair<A, B> { a: A, b: B }\ntype P0 = Pair<fn() -> i32, fn() -> i32>\n' + pairs
            + 'interface Dup { fn dup(self: &Self) -> Self }\n'
            + 'impl Dup for P%d { fn dup(self: &Self) -> Self { return *self } }\n' % depth + MAIN)


def constant_bytes(count):
    return 'const A: [%d]u8 = {}\nfn main() -> i32 { return @cast<i32>(A[5]) }\n' % count


def table(count):
    return ('const T: [{0}]u32 = {{ {1} }}\nfn f(i: usize) -> u32 requires {{ i < {0} }} ensures {{ result < {0} }} '
            '{{ return T[i] }}\n').format(count, ', '.join(map(str, range(count))))


def calls(count, contract_every=1000):
    links = ''.join('fn k%d(x: &mut u32)%s { k%d(x) }\n' % (i, '' if i % contract_every else ' ensures { true }', i - 1)
                    for i in range(1, count + 1))
    return 'fn k0(x: &mut u32) { *x = 1 }\n' + links


DROP = 'impl<T> Drop for Wrap<T> { fn drop(self: &mut Self) {} }\n'
MADE = {
    # `silk verify` crashes on what `silk` builds: it works on the usual stack of 8 MiB, a build on a larger one.
    # The limit is about 380 ifs, or some more with a compiler that LLVM built.
    'crash_verify_ifs.silk': lambda: nested_ifs(2000),
    'crash_verify_ifs_ok.silk': lambda: nested_ifs(100),
    'crash_verify_sum.silk': lambda: long_sum(4000),
    # A build crashes without a message on very deep nesting (3000 ifs, or 9000 with a compiler that LLVM built).
    'crash_build_ifs.silk': lambda: nested_ifs(20000),
    'crash_build_ifs_ok.silk': lambda: nested_ifs(1000),
    'crash_build_closures.silk': lambda: nested(20000, 'const f = || { ', '}', end='\n return 0 }\n'),
    # At 257 entries the verifier switches from individual choices to a range.
    # The first and last entries are the only witnesses against the tighter bounds.
    'prove_table_257.silk': lambda: table(257) + (
        'fn tooHigh(i: usize) -> u32 requires { i < 257 } ensures { result > 0 } { return T[i] }\n'
        'fn tooLow(i: usize) -> u32 requires { i < 257 } ensures { result < 256 } { return T[i] }\n'),
    'prove_table_256_ok.silk': lambda: table(256),
    # Calls without contracts are followed 96 deep.
    'prove_calls_100.silk': lambda: calls(100) + 'fn top(x: &mut u32) ensures { *x == 1 } { k100(x) }\n',
    'prove_calls_60_ok.silk': lambda: calls(60) + 'fn top(x: &mut u32) ensures { *x == 1 } { k60(x) }\n',
    # A worker used to lose the effect of a deep call unless it had already proved one of the helpers.
    'prove_calls_400_changes.silk': lambda: calls(400, 50) + 'fn top(x: &mut u32) -> u32 ensures { result == 5 } {\n'
                                    '  k400(x)\n  var t = 0u32\n  k400(&mut t)\n  t = 5\n  k400(x)\n  return t\n}\n',
    # The time used to grow with the square of the depth or count, the cube of the closures, the fifth power of the wraps.
    'slow_parentheses.silk': lambda: nested(10000, '(', ')', 'fn main() -> i32 { return ', '0', ' }\n'),
    'slow_parentheses_ok.silk': lambda: nested(1000, '(', ')', 'fn main() -> i32 { return ', '0', ' }\n'),
    'slow_match.silk': lambda: nested_match(4000),
    'slow_match_ok.silk': lambda: nested_match(400),
    'slow_record_chain.silk': lambda: record_chain(1500),
    'slow_record_chain_ok.silk': lambda: record_chain(150),
    'slow_closures_in_type.silk': lambda: closure_tree(9),
    'slow_closures_in_type_ok.silk': lambda: closure_tree(5),
    'slow_wraps_with_drop.silk': lambda: wrapped(100, DROP),
    'slow_wraps_without_drop_ok.silk': lambda: wrapped(100, ''),
    # 1000 loops inside each other took 20 seconds. The time still grows with the square of the depth.
    'slow_verify_loops.silk': lambda: nested_loops(1000),
    'slow_verify_loops_ok.silk': lambda: nested_loops(100),
    # A constant array of zeros takes six times its size of memory, and the time to fill it.
    'slow_constant_array.silk': lambda: constant_bytes(300000000),
    'slow_constant_array_ok.silk': lambda: constant_bytes(10000000),
}
Row = collections.namedtuple('Row', 'file ask today right gap')


def limited(silk, seconds):
    """A script that runs the compiler with a limit of processor time, which a busy machine does not change."""
    path = os.path.join(common.TEMP, 'silk-%d' % seconds)
    if not os.path.exists(path):
        with open(path, 'w') as f:
            f.write('#!/bin/sh\nulimit -c 0\nulimit -St %d\nexec %s "$@"\n' % (seconds, shlex.quote(silk)))
        os.chmod(path, 0o755)
    return path


def answer(silk, row):
    path = os.path.join(common.TEMP if row.file in MADE else FOLDER, row.file)
    what, *options = shlex.split(row.ask)
    text = options.pop(0) if what == 'says' else ''
    seconds = int(options.pop(0)[:-1]) if options and re.fullmatch(r'\d+s', options[0]) else SECONDS
    silk = limited(silk, seconds)
    if what == 'repeat':
        first = answer(silk, row._replace(ask='verify ' + shlex.join(options)))
        again = (answer(silk, row._replace(ask='verify ' + shlex.join(options))) for _ in range(59))
        return 'differs' if any(a != first for a in again) else first
    exe = '%s-%s' % (os.path.join(common.TEMP, row.file), what)
    does_build = what in ('build', 'run')
    result = common.build(silk, path, exe, *options) if does_build else common.verify(silk, path, *options)
    if result.code in (common.HANG, -24, 152):
        return 'too long'
    if common.crashed(result):
        return 'crash'
    if common.codes(result.text) or does_build and result.code:
        return ' '.join(['refused'] + common.codes(result.text))
    if does_build:
        return 'ok' if what == 'build' else common.memcheck(exe)[0]
    if text:
        return 'said' if text in result.text else 'not said'
    found = {name.split('.')[-1]: outcome.replace(' ', '-') for outcome, name in common.outcomes(result.text)}
    return ' '.join('%s=%s' % (name, found.get(name, 'silent')) for name, _ in parts(row.right, row.right))


def parts(text, right):
    """[(contract, its part of `text`)] for the contracts that `right` names, or one part for the whole answer."""
    if '=' not in right:
        return [('', text)]
    known = dict(p.split('=') for p in text.split()) if '=' in text else {}
    return [(name, known.get(name, text)) for name in (p.split('=')[0] for p in right.split())]


def is_right(text, right):
    return any(r in ('any', text) or text.startswith(r + ' ')
               or r == 'open' and text in ('failed', 'unknown', 'conditional') for r in right.split('/'))


def is_open(row, text):
    return any(not is_right(t, r) for (_, t), (_, r) in zip(parts(text, row.right), parts(row.right, row.right)))


def compare(row, new):
    """Prints what changed, and returns whether something that was right is not any more."""
    broken = False
    for (name, old_part), (_, new_part), (_, right) in zip(*(parts(t, row.right) for t in (row.today, new, row.right))):
        if old_part == new_part:
            continue
        was, now = is_right(old_part, right), is_right(new_part, right)
        broken |= was and not now
        word = 'BROKEN ' if was and not now else 'closed ' if now and not was else 'changed'
        print('%s %s%s (%s): %s, was %s, right is %s   [%s]'
              % (word, row.file, name and ' ' + name, row.ask, new_part, old_part, right, row.gap), flush=True)
    return broken


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', nargs='?', help='the compiler (not needed for --list)')
    parser.add_argument('-j', type=int, default=os.cpu_count(), metavar='JOBS', help='programs at the same time')
    parser.add_argument('--only', default='', metavar='TEXT', help='only lines whose file or gap has this text')
    parser.add_argument('--verify-only', action='store_true', help='skip build and valgrind rows')
    parser.add_argument('--list', action='store_true', help='print the table and run nothing')
    parser.add_argument('--write', action='store_true', help='store the answers in the table')
    options = parser.parse_args()
    with open(TABLE) as f:
        head, *lines = f.read().splitlines()
    rows = [Row(*line.split('\t')) for line in lines]
    chosen = [r for r in rows if options.only in r.file or options.only in r.gap]
    if options.verify_only:
        chosen = [r for r in chosen if r.ask.split()[0] not in ('run', 'build')]
    if options.list:
        for r in chosen:
            print('%-7s %-46s %s\n%8stoday %s\n%8sright %s   [%s]'
                  % ('open' if is_open(r, r.today) else 'right', r.file, r.ask, '', r.today, '', r.right, r.gap))
        return 0
    if not options.silk or (any(r.ask.split()[0] == 'run' for r in chosen) and not shutil.which('valgrind')):
        parser.error('valgrind is missing (apt install valgrind)' if options.silk else 'the path of silk is missing')
    for name in {r.file for r in chosen} & set(MADE):
        with open(os.path.join(common.TEMP, name), 'w') as f:
            f.write(MADE[name]())
    silk = os.path.abspath(options.silk)
    for seconds in range(1, SECONDS + 1):  # before the threads start, which would race for them
        limited(silk, seconds)
    with concurrent.futures.ThreadPoolExecutor(options.j) as pool:
        answers = dict(zip(chosen, pool.map(lambda r: answer(silk, r), chosen)))
    broken = sum([compare(r, new) for r, new in answers.items()])
    still_open = collections.Counter(r.file.split('_')[0] for r, new in answers.items() if is_open(r, new))
    if options.write:
        with open(TABLE, 'w') as f:
            f.write('\n'.join([head] + ['\t'.join(r._replace(today=answers.get(r, r.today))) for r in rows]) + '\n')
    print('%d questions, %d broken, %d open: %s' % (len(chosen), broken, sum(still_open.values()),
                                                   ', '.join('%s %d' % kind for kind in sorted(still_open.items()))))
    return 1 if broken else 0


if __name__ == '__main__':
    sys.exit(main())
