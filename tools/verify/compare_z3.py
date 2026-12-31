#!/usr/bin/env python3
"""Asks Z3 every question that `silk verify --smt-out` writes and compares the answers.

    tools/verify/compare_z3.py path/to/silk                      the standard library and the contracts of tests.silk
    tools/verify/compare_z3.py path/to/silk --compiler           and the contracts of the compiler
    tools/verify/compare_z3.py path/to/silk [--root DIR] FILE... only these entry files

`compiler/src/lang/verify/tests.silk` holds small functions with right and wrong contracts in one string, and none that
`silk verify` could be asked about. So this builds a program from the sources of the compiler that proves them and
prints the questions, with four lines of tests.silk changed in a temporary copy. For this set `--source` is what is
tested, by default compiler/src of this checkout, and `path/to/silk` only compiles it.

The output has a line for each question where `sat` stands against `unsat`, a table for each set, and the names of the
contracts with an answer of `unsat` that Z3 left open: these rest on Silk alone. With `--second` such questions are
asked again, in two other ways for 20 s each, which takes some minutes. With `--list` there is a line for each question
that only one side decided. With `--out DIR` contradictions go to DIR and undecided questions to DIR/open. Equal questions are
asked once.

With --check-solver, require the replay records and totals from the same version of Silk. Also ask Z3 whether a recorded integer translation, branch condition or memory selection can disagree with the direct reference
formulas and whether any recorded obligation of a proposed proof can fail. Also ask for a common entry and return
model. A violation found by either solver or the absence of a model is an error. This mode applies to CLI entry files, including the
library and compiler. The embedded tests.silk harness still asks its usual questions.

By default terms are rewritten before they are written, so this checks the reasoner and the SAT solver on real questions, and
neither the rewrite rules (check_rules.py) nor the lowering and the execution. A contract that rewriting alone proves
has no question. Real contracts are also rarely wrong by one, so an error of one in a bound of the reasoner can stay
unseen here, while fuzz_solver.py finds it. So run that first. A file that its `--out` keeps can be given here as
FILE: it tells whether the reasoner or the SAT solver is wrong, or what comes before them.

`unknown` on one side is no contradiction. Z3 gets little time for a question (`--z3-ms`), so how many it leaves open
depends on the machine. Where Silk says `sat`, Z3 gets a quarter of it: a wrong `sat` can lose a proof but not make a
false one. With `--z3-ms 10000` only a few are left, in some minutes.
Exit status: 0 if no answer contradicts, 1 after a contradiction, 2 if there is nothing to ask or a run failed.
With --confirm-unsat, any remaining Silk refutations are checked with cvc5 or Bitwuzla (15 s each).
Exit 3 if any refutation still lacks independent confirmation or there were none.
This checks refutations only. A contract can remain partial or unknown.
Needs Z3 for Python and, for --confirm-unsat, the selected fallback Python package."""
import argparse, collections, os, re, sys, time
from concurrent.futures import ProcessPoolExecutor
import common

z3 = common.z3()
COMPARISONS = {'integer': 'integer operations', 'branch': 'branch comparisons',
               'memory': 'memory comparisons', 'obligation': 'proof obligations'}
MARKERS = tuple(f'; {kind} comparison\n' for kind in COMPARISONS)

# For `--second`: another solver for bit vectors, and plain bit blasting.
SECOND_SECONDS = 20
SECOND_WAYS = ["z3.SimpleSolver(); solver.set('smt.bv.solver', 2)",
               "z3.Then('simplify', 'propagate-values', 'solve-eqs', 'bit-blast', 'sat').solver()"]
SECOND = """import resource, sys, z3
resource.setrlimit(resource.RLIMIT_AS, (3 << 30, 3 << 30))
solver = %s
solver.from_string(sys.stdin.read())
print(solver.check())"""

# What the harness needs of tests.silk: (how often the text is there, the text, what replaces it).
CHANGES = [
    (1, 'fn outcomes(a: AllocRef)', 'pub fn outcomes(a: AllocRef)'),
    (1, 'var checker = try Checker.new(a, &program)',
     'var checker = try Checker.new(a, &program)\n  checker.executor.isExporting = true'),
    (1, 'try describe(&mut text, &program, &report, i)\n',
     'try text.pushStr("; contract ")\n    try describe(&mut text, &program, &report, i)\n'
     '    try text.pushBytes(checker.executor.script.asBytes())\n'),
    (1, 'try describe(&mut text, &program, &report, implementations.all.at(i).target)\n',
     'try text.pushStr("; contract ")\n'
     '    try describe(&mut text, &program, &report, implementations.all.at(i).target)\n'
     '    try text.pushBytes(checker.executor.script.asBytes())\n'),
]
HARNESS = '''import driver.heap { Heap }
import std.io as io
import std.mem.allocator { AllocRef }
import verify_tests { outcomes }

pub fn main() -> i32 {
  var heap = Heap.new()
  const a = unsafe { AllocRef.from(&mut heap) }
  match outcomes(a) {
    .Ok(text) => {
      io.writeStdout(text.asBytes())
      return 0
    },
    .Err(_) => { return 1 },
  }
}
'''


def stop(message):
    print(message)
    sys.exit(2)


def replay_counts(scripts):
    """Match each replay with its question before deduplicating formulas."""
    counts = [0, 0, 0]
    for contract, script in scripts.items():
        for index, question in enumerate(script.split('(reset)')[1:]):
            formula, separator, result = question.partition('(check-sat)\n')
            lines = result.splitlines()
            where = f'{contract} question {index}'
            if not separator or not lines or lines[0] not in ('; sat', '; unsat', '; unknown'):
                stop(f'{where}: missing answer')
            original = not formula.lstrip().startswith(MARKERS + ('; reachability\n',))
            trivial = '(assert (= #b0 #b1))' in formula.splitlines()
            if len(lines) == 1:
                if original and not trivial and lines[0] == '; unsat':
                    stop(f'{where}: missing replay for nontrivial refutation')
                continue
            note = re.fullmatch(r'; replay (confirmed|disagreement|not started|incomplete circuit|rejected|unfinished search)'
                                r'(?:, speculative)?, budget (\d+), work (\d+)', lines[1])
            if len(lines) != 2 or not note or not original or trivial:
                stop(f'{where}: unexpected replay record')
            state, budget, work = note.groups()
            if (int(budget) == 0) != (state == 'not started') or (int(budget) == 0 and int(work) != 0):
                stop(f'{where}: inconsistent replay budget')
            if lines[0] != ('; unsat' if state == 'confirmed' else '; unknown'):
                stop(f'{where}: replay disagrees with answer')
            if state in ('disagreement', 'rejected'):
                stop(f'{where}: verification reported {state} replay')
            counts[int(state != 'confirmed')] += 1
    return counts


def exported(silk, path, root, budget, check_solver=False):
    """Verifies an entry file: ({contract: its questions as text}, last line of the output)."""
    folder = os.path.join(common.TEMP, 'questions%d' % len(os.listdir(common.TEMP)))
    flags = ['--check-solver'] if check_solver else []
    run = common.verify(silk, path, '--smt-out', folder, '--budget', str(budget), *flags, root=root, timeout=1800)
    last = run.text.strip().split('\n')[-1]
    if common.crashed(run) or not os.path.isdir(folder):
        stop('silk verify %s wrote no questions (exit status %s):\n%s' % (path, run.code, run.text[-3000:]))
    scripts = {}
    for name in sorted(os.listdir(folder)):
        with open(os.path.join(folder, name)) as f:
            scripts[name[:-len('.smt2')]] = f.read()
    if check_solver:
        totals = {kind: [0, 0] for kind in COMPARISONS}
        models = [0, 0]
        for contract, _, text, answer in questions_of(scripts):
            if text.startswith(MARKERS):
                entry = re.match(r'; (integer|branch|memory|obligation) comparison\n; operations ([1-9]\d*)\n', text)
                if not entry:
                    stop(f'{contract}: malformed comparison')
                totals[entry[1]][int(answer != 'unsat')] += int(entry[2])
            elif text.startswith('; reachability\n'):
                models[int(answer != 'sat')] += 1
        checked = re.findall(r'^(\d+) original solver refutations checked, (\d+) incomplete, (\d+) disagreements$', run.text, re.M)
        if len(checked) != 1 or replay_counts(scripts) != list(map(int, checked[0])):
            stop(f'{path}: exported replay counts differ from the report')
        count = re.search(r'^(\d+) reachability models confirmed, (\d+) unconfirmed$', run.text, re.M)
        if not count or models != list(map(int, count.groups())):
            stop(f'{path}: exported reachability counts differ from the report')
        for kind, label in COMPARISONS.items():
            counts = re.search(rf'^(\d+) {label} confirmed, (\d+) unconfirmed$', run.text, re.M)
            if not counts or totals[kind] != list(map(int, counts.groups())):
                stop(f'{path}: exported {kind} counts differ from the report')
        if 'has a solver disagreement' in run.text or 'the SAT checker rejected' in run.text:
            stop(f'{path}: verification reported inconsistent evidence')
    return scripts, last


def exported_tests(silk, source):
    """The same for the contracts of tests.silk, by a program that links to the sources of the compiler."""
    root = os.path.join(common.TEMP, 'tests')
    os.mkdir(root)
    for entry in os.listdir(source):
        os.symlink(os.path.join(source, entry), os.path.join(root, entry))
    with open(os.path.join(source, 'lang/verify/tests.silk')) as f:
        text = f.read()
    for times, old, new in CHANGES:
        if text.count(old) != times:
            stop('tests.silk has changed: `%s` is not there once. Change CHANGES in compare_z3.py.' % old.strip())
        text = text.replace(old, new)
    for name, content in (('verify_tests.silk', text), ('compare_z3.silk', HARNESS)):
        with open(os.path.join(root, name), 'w') as f:
            f.write(content)
    exe = os.path.join(common.TEMP, 'compare_z3')
    made = common.build(silk, os.path.join(root, 'compare_z3.silk'), exe, timeout=1800)
    if made.code != 0:
        stop('cannot build the program for tests.silk:\n' + made.text[:3000])
    run = common.start([exe], 600)
    if run.code != 0:
        stop('the program for tests.silk ended with %s:\n%s' % (run.code, run.text[-2000:]))
    parts = re.split(r'^; contract (\S+) (\w+).*\n', run.text, flags=re.M)
    said = collections.Counter(parts[2::3])
    return dict(zip(parts[1::3], parts[3::3])), '%d contracts: %s' % (
        sum(said.values()), ', '.join('%d %s' % (n, outcome.lower()) for outcome, n in said.items()))


def questions_of(scripts):
    """[(contract, number of the question, its text, answer of Silk)]"""
    found = []
    for contract, script in scripts.items():
        parts = re.split(r'^; (sat|unsat|unknown)\n', script, flags=re.M)
        for i in range(0, len(parts) - 1, 2):
            text = parts[i][parts[i].rindex('(reset)') + len('(reset)'):].replace('(check-sat)', '').strip()
            found.append((contract, i // 2, text, parts[i + 1]))
    return found


def ask(job):
    """What Z3 answers and the milliseconds it took."""
    text, milliseconds = job
    solver = z3.SolverFor('QF_BV')
    solver.set('timeout', milliseconds)
    solver.set('max_memory', 1000)  # in megabytes
    solver.from_string(text)
    start = time.time()
    return str(solver.check()), (time.time() - start) * 1000


def ask_again(text):
    """Asks in two other ways. Each is a process of its own, as these ways do not always keep to a limit."""
    for way in SECOND_WAYS:
        start = time.time()
        run = common.start([sys.executable, '-c', SECOND % way], SECOND_SECONDS, input=text)
        if run.code == 0 and run.text.strip() in ('sat', 'unsat'):
            break
    else:
        return 'unknown', SECOND_SECONDS * 1000
    return run.text.strip(), (time.time() - start) * 1000


def ask_bitwuzla(text):
    """Parse the exact same assertions as Z3 and check the resulting formula once."""
    import bitwuzla

    manager = bitwuzla.TermManager()
    options = bitwuzla.Options()
    options.set(bitwuzla.Option.TIME_LIMIT_PER, 15000)
    parser = bitwuzla.Parser(manager, options, 'smt2')
    parser.parse(text, parse_only=True, parse_file=False)
    solver = parser.bitwuzla()
    if not solver.get_assertions():
        raise ValueError('no assertions in the exported question')
    return str(solver.check_sat())


def ask_cvc5(text):
    """Independent fallback for generated QF_BV declarations, definitions and assertions."""
    import cvc5

    manager = cvc5.TermManager()
    solver = cvc5.Solver(manager)
    solver.setOption('tlimit-per', '15000')
    parser = cvc5.InputParser(solver)
    parser.setStringInput(cvc5.InputLanguage.SMT_LIB_2_6, text, 'silk')
    while True:
        command = parser.nextCommand()
        if command.isNull():
            break
        response = command.invoke(solver, parser.getSymbolManager()).strip()
        if response:
            raise ValueError(f'cvc5 rejected the exported question: {response}')
    return str(solver.checkSat()).split()[0]


def compare(pool, title, scripts, last, options, group):
    """Compares one set and prints about it. Return the answer pairs and contradiction count."""
    questions = questions_of(scripts)
    if not questions:
        stop('%s: no question was written (%s)' % (title, last))
    said = {text: mine for _, _, text, mine in questions}
    jobs = [(text, max(1, options.z3_ms // (4 if mine == 'sat' else 1))) for text, mine in said.items()]
    answers = dict(zip(said, pool.map(ask, jobs, chunksize=4)))
    if options.second:
        left = list(dict.fromkeys(q[2] for q in questions if q[3] == 'unsat' and answers[q[2]][0] == 'unknown'))
        answers.update(zip(left, pool.map(ask_again, left)))
    confirmed = {}
    if options.confirm_unsat:
        left = list(dict.fromkeys(q[2] for q in questions if q[3] == 'unsat' and answers[q[2]][0] == 'unknown'))
        fallback = ask_bitwuzla if options.fallback == 'bitwuzla' else ask_cvc5
        confirmed = dict(zip(left, pool.map(fallback, left)))
    counts, wrong, alone = collections.Counter(), 0, collections.Counter()
    for index, (contract, i, text, mine) in enumerate(questions):
        theirs, took = answers[text]
        provider = 'Z3'
        if mine == 'unsat' and text in confirmed:
            extra = confirmed[text]
            print(f'  {contract}, question {i}: Silk unsat, Z3 unknown, {options.fallback} {extra}')
            if extra in ('sat', 'unsat'):
                provider, theirs = options.fallback, extra
        counts[mine, theirs if provider == 'Z3' else provider + ' ' + theirs] += 1
        invalid = text.startswith(MARKERS) and 'sat' in (mine, theirs)
        if text.startswith('; reachability\n'):
            invalid = 'unsat' in (mine, theirs)
        if invalid or {mine, theirs} == {'sat', 'unsat'}:
            wrong += 1
            what = text.split()[1].upper() + ' MISMATCH' if invalid else 'CONTRADICTION'
            print(f'{what} in {contract}, question {i}: silk {mine}, {provider} {theirs}')
            if options.out:
                os.makedirs(options.out, exist_ok=True)
                with open(os.path.join(options.out, '%s.%d.smt2' % (contract, i)), 'w') as f:
                    f.write(f'; silk: {mine}, {provider}: {theirs}\n{text}\n(check-sat)\n')
        if options.out and 'unknown' in (mine, theirs):
            folder = os.path.join(options.out, 'open')
            os.makedirs(folder, exist_ok=True)
            with open(os.path.join(folder, f'{group}-{index}.smt2'), 'w') as f:
                title_line = f'{title} {contract}, question {i}, silk {mine}, Z3 {theirs}'
                f.write('; ' + title_line.replace('\n', ' ') + '\n' + text + '\n(check-sat)\n')
        if (mine, theirs) == ('unsat', 'unknown'):
            alone[contract] += 1
        if options.list and 'unknown' in (mine, theirs) and mine != theirs:
            print('  %s, question %d: silk %s, Z3 %s after %.0f ms' % (contract, i, mine, theirs, took))
    print('%s: %s\n%s: %d questions, %d distinct' % (title, last, title, len(questions), len(said)))
    for (mine, theirs), n in sorted(counts.items()):
        if theirs.startswith(('cvc5 ', 'bitwuzla ')):
            print(f'  silk {mine} {theirs} {n}')
        else:
            print('  silk %-8s Z3 %-8s %d' % (mine, theirs, n))
    if alone:
        print('  unsat by Silk alone: ' + ', '.join('%s (%d)' % pair for pair in alone.items()))
    sys.stdout.flush()
    return counts, wrong


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='the compiler to test')
    parser.add_argument('files', nargs='*', help='entry files instead of the usual sets')
    parser.add_argument('--root', help='`--root` for the files, by default the folder of each')
    parser.add_argument('--source', default=os.path.join(common.REPO, 'compiler/src'), help='sources of the compiler')
    parser.add_argument('--budget', type=int, default=600000, help='`--budget` for the files and the standard library')
    parser.add_argument('--check-solver', action='store_true', help='include integer, branch, memory and obligation checks for CLI entries')
    parser.add_argument('--compiler', action='store_true', help='also the compiler, with a budget of 30000000')
    parser.add_argument('--z3-ms', type=int, default=1000, help='time for one question, in milliseconds')
    parser.add_argument('--confirm-unsat', action='store_true', help='require external confirmation of every Silk refutation, using a fallback if Z3 times out')
    parser.add_argument('--fallback', choices=['cvc5', 'bitwuzla'], help='second solver with --confirm-unsat (default cvc5)')
    parser.add_argument('--second', action='store_true', help='ask again about each `unsat` that Z3 left open')
    parser.add_argument('--list', action='store_true', help='show each question that only one side decided')
    parser.add_argument('--out', help='save contradictions here and undecided questions under open/')
    parser.add_argument('-j', '--jobs', type=int, default=os.cpu_count())
    options = parser.parse_args()
    if options.confirm_unsat:
        from importlib.util import find_spec
        options.fallback = options.fallback or 'cvc5'
        if not find_spec(options.fallback):
            parser.error(f'--confirm-unsat needs {options.fallback}: python3 -m pip install {options.fallback}')
    elif options.fallback:
        parser.error('--fallback requires --confirm-unsat')
    silk, start = os.path.abspath(options.silk), time.time()
    sets = []
    for path in options.files:
        sets.append((path, lambda path=path: exported(silk, path, options.root, options.budget, options.check_solver)))
    if not options.files:
        library, compiler = common.STDLIB, os.path.abspath(options.source)
        sets.append(('stdlib', lambda: exported(silk, os.path.join(library, 'tests.silk'), library, options.budget, options.check_solver)))
        sets.append(('tests.silk', lambda: exported_tests(silk, compiler)))
        if options.compiler:
            entry = os.path.join(compiler, 'main.silk')
            sets.append(('compiler', lambda: exported(silk, entry, compiler, 30000000, options.check_solver)))
    counts, wrong = collections.Counter(), 0
    with ProcessPoolExecutor(options.jobs) as pool:
        for group, (title, make) in enumerate(sets):
            answers, bad = compare(pool, title, *make(), options, group)
            counts.update(answers)
            wrong += bad
    open_questions = sum(n for pair, n in counts.items() if 'unknown' in pair)
    print('compare_z3, %.0f s: %d questions, %d contradictions, %d undecided by one or both, %d unsat by Silk alone' % (
        time.time() - start, sum(counts.values()), wrong, open_questions, counts['unsat', 'unknown']))
    if wrong:
        return 1
    if options.confirm_unsat and (counts['unsat', 'unknown'] or not any(k[0] == 'unsat' for k in counts)):
        print('Missing independent confirmation of Silk refutations.')
        return 3
    return 0


if __name__ == '__main__':
    sys.exit(main())
