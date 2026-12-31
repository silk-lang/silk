#!/usr/bin/env python3
"""Makes random programs with true and false contracts and compares what `silk verify` says with what they do.

    tools/verify/fuzz_programs.py path/to/silk [--kind memory] [--seconds 45] [--seed 1] [--out DIR]

The kinds of programs take turns and share the time:
  numbers   integer functions of 8 to 128 bits with branches, short loops and small arrays
  memory    writes through references, slices, enums, closures and helpers, in loops that say little about them
  pointers  `unsafe` code with valid raw pointers to locals, arrays, fields and two places outside that may be one
  calls     about 30 helpers with and without contracts: `dyn`, function pointers, effects, `drop`, globals, recursion
  cache     edits a small project and compares the answers of `silk verify` with and without its cache

For each batch of functions the tool builds a program at -O0 and at -O2 and runs both with many inputs. That tells which
facts hold and which are broken. It writes both sorts as contracts, runs every contract function again to count the runs
that break it, and asks `silk verify`, with -O2 for every second batch. Then it puts the inputs of every counterexample
into one more program and runs that, at -O0 or -O2 by turns.

These are findings. Each prints a line, and its program goes to --out, cut down to the function that shows it. Without
--out the first two programs are printed:
  FALSE PROOF        a contract is proved, partial or conditional, and a run breaks it. The program is one file: `silk
                     verify` proves the contract, and running it prints how many runs broke it
  WRONG REFUTATION   a contract is refuted, but its inputs do not break it, or it is known to hold for all inputs
  O0 AND O2 DIFFER   the two builds print different things. One of them, or the generator, is wrong
  PROGRAM STOPS      a program ends with a signal or hangs. The generators only make code that runs to its end
  COMPILER CRASH     the compiler ends with a signal or a panic, or does not end
  CONTRACT REFUSED   a program builds, but `silk verify` prints no answer for one of its contracts
  CACHE DIFFERS      the answer with a kept cache is not the one of a fresh proof
Only a false proof and a stale answer of the cache mean that `silk verify` says too much. The others are faults as well.

The table counts contracts. `broken` ones have a run that breaks them, `kept` ones do not:
  broken failed      right: refuted
  broken unknown     allowed: `silk verify` could not decide. It is no measure of strength, as many loops and helpers
                     hide what a proof would need, on purpose
  kept proved        right, including termination
  kept partial       right for calls that return, termination still unresolved
  kept unknown       allowed, for the same reason
  kept failed        `silk verify` refuted a contract that no run broke. That is right when it found inputs that the
                     random runs missed, and that is what the check of the counterexample decides: all that are not
                     listed as WRONG REFUTATION did break their contract. `numbers` with a `requires` and `calls` try
                     every allowed input, so there it is always a finding
  inputs run         counterexamples that were run. Those with a slice of more than 1000 elements are left out
  refused            functions that the compiler did not build. A few are normal. If it is many, the language has
                     changed and the generator must follow

Truth comes from runs, so a contract that only rare inputs break can count as kept. A false proof of such a contract is
not seen. Not generated: threads, atomics, floats, vectors, containers of the library, 32 bit targets, recursion through
several functions, and loops whose index leaves an object only after many turns.

A batch depends only on its kind and seed: `--kind memory --seed 17 --batches 1` repeats the one that a finding names.
A run counts up from --seed, so give a new one, such as 1000000, for programs that were not tried before. After a change
of `silk verify`, ten minutes (`--seconds 600`) are worth more than the default.

Exit status: 0 if there is no finding, 1 if there is one, 2 if the tool cannot work, also when a kind refuted or proved
nothing in five batches or more. It stops early after --most findings."""
import argparse, collections, os, random, re, shutil, sys, threading, time
import common
from fuzz_cache import Cache
from fuzz_calls import Calls
from fuzz_memory import Memory
from fuzz_numbers import Numbers
from fuzz_parts import indented
from fuzz_pointers import Pointers

KINDS = {kind.name: kind for kind in (Numbers, Memory, Pointers, Calls, Cache)}
LEVELS = '-O0', '-O2'
ACCEPTED = 'proved', 'partial', 'conditional'


class Refused(Exception):
    """The compiler does not build a program of the generator."""


class Batch:
    """One batch of programs in a folder of its own."""

    def __init__(self, silk, kind, seed):
        self.silk, self.kind, self.seed = silk, KINDS[kind](), seed
        self.folder = os.path.join(common.TEMP, '%s-%d' % (kind, seed))
        self.counts = collections.Counter()
        self.findings = []  # (what, details, program)
        self.options = ['-O2'] if seed % 2 == 0 else []
        self.functions = 0  # those that are left

    def run(self):
        os.makedirs(self.folder)
        rng = random.Random('%s %d' % (self.kind.name, self.seed))
        try:
            if isinstance(self.kind, Cache):
                self.kind.run(self, rng)
            else:
                self.compare(rng)
        except Refused as refused:
            self.counts['refused'] += self.functions
            self.counts['first error: %s' % refused] += 1
        finally:
            shutil.rmtree(self.folder, True)
        return self

    def compare(self, rng):
        functions = self.kind.functions(rng)
        functions, rows = self.probe(functions)
        if not rows:
            return
        claims = self.kind.claims(rng, functions, rows)
        trials = self.outputs('trial', self.trials(claims))
        if not trials:
            return
        broken = {claims[int(line.split()[0])].name: int(line.split()[1]) for line in trials.splitlines()}
        said, told = self.prove('trial')
        for claim in claims:
            self.judge(claim, broken[claim.name], said.get(claim.name))
        for name, outcome in said.items():  # the contracts of the helpers are all true
            if name not in broken and outcome == 'failed':
                self.find('WRONG REFUTATION', 'the helper `%s` keeps its contract' % name, self.trials(claims[:1]))
        self.check_inputs(claims, told)

    def find(self, what, details, program):
        self.findings.append((what, details, program))

    def write(self, name, text):
        path = os.path.join(self.folder, name + '.silk')
        with open(path, 'w') as file:
            file.write(text)
        return path

    def outputs(self, name, text, levels=LEVELS):
        """What the program prints, the same at all `levels`, or None after a finding. Raises `Refused`."""
        path, printed = self.write(name, text), []
        for level in levels:
            exe = os.path.join(self.folder, name + level)
            built = common.build(self.silk, path, exe, level)
            if common.crashed(built):
                self.find('COMPILER CRASH', 'building with %s: %s' % (level, built.text[-300:]), text)
                return None
            if built.code:
                raise Refused(built.text)
            ran = common.start([exe], 120)
            if ran.code != 0:
                self.find('PROGRAM STOPS', 'with %s: %s' % (level, ran.code), text)
                return None
            printed.append(ran.text)
        if printed[0] != printed[-1]:
            self.find('O0 AND O2 DIFFER', self.difference(*printed), text)
            return None
        return printed[0]

    def difference(self, plain, optimized):
        for x, y in zip(plain.splitlines(), optimized.splitlines()):
            if x != y:
                return 'the first line that differs is `%s` at -O0 and `%s` at -O2' % (x[:100], y[:100])
        return 'one prints more lines'

    def probe(self, functions):
        """The functions that compile, and the numbers that each one prints. The borrow checker refuses some."""
        for _ in range(12):
            self.functions = len(functions)
            text = self.kind.probe(functions)
            try:
                printed = self.outputs('probe', text)
                break
            except Refused as refused:
                wrong = [int(line) for line in re.findall(r'\.silk:(\d+):\d+[^\n]*error', str(refused))]
                kept = [f for f in functions if not any(self.holds(text, f, line) for line in wrong)]
                if not kept or len(kept) == len(functions):
                    raise
                self.counts['refused'] += len(functions) - len(kept)
                functions = kept
        else:
            raise Refused('too many errors')
        if printed is None:
            self.narrow(functions)
            return functions, None
        rows = [list(map(int, line.split())) for line in printed.splitlines()]
        return functions, {row[0]: row[1:] for row in rows}

    def holds(self, text, function, line):
        first = text[:text.index(function.source)].count('\n') + 1
        return first <= line < first + function.source.count('\n')

    def narrow(self, functions):
        """Replaces the program of the last finding by one with a single function, if that shows it too."""
        what, _, _ = self.findings[-1]
        for function in functions:
            count = len(self.findings)
            try:
                self.outputs('narrow', self.kind.probe([function]))
            except Refused:
                continue
            if len(self.findings) > count and self.findings[-1][0] == what:
                self.findings = self.findings[:count - 1] + self.findings[-1:]
                return
            del self.findings[count:]

    def trials(self, claims):
        """A program with the contracts. It prints the place of each in `claims` and how many runs break it."""
        text = self.kind.prelude
        for k, claim in enumerate(claims):
            text += '%sfn trial%d() -> u32 {\n%s}\n' % (claim.source, k, self.kind.trial(claim))
        calls = ''.join('  put(%d)\n  put(trial%d())\n  newLine()\n' % (k, k) for k in range(len(claims)))
        return text + 'fn main() -> i32 {\n%s  return 0\n}\n' % calls

    def prove(self, name):
        """{contract: outcome} and {contract: (message, inputs)} of a program that was written before."""
        path = os.path.join(self.folder, name + '.silk')
        result = common.verify(self.silk, path, '-j', '1', *self.options, timeout=120)
        if common.crashed(result):
            with open(path) as file:
                self.find('COMPILER CRASH', '`silk verify`: %s' % result.text[-300:], file.read())
            return {}, {}
        said = {contract.split('.', 1)[-1]: outcome for outcome, contract in common.outcomes(result.text)}
        told = {}
        for message, contract, inputs in re.findall(
                r'error: ([^\n]*)\n  in the contract of `([^`]*)`[^\n]*\n  with ([^\n]*)', result.text):
            values = dict((k.strip(), v) for k, v in re.findall(r'([^=,{}]+) = (\{[^}]*\}|[^,]*)', inputs))
            told.setdefault(contract.split('.', 1)[-1], (message, values))
        if not said:
            self.counts['first error: ' + result.text[:300]] += 1
        return said, told

    def judge(self, claim, broken, outcome):
        self.counts['contracts'] += 1
        if outcome is None:
            if not any(what == 'COMPILER CRASH' for what, _, _ in self.findings):
                self.find('CONTRACT REFUSED', '`%s` got no answer' % claim.name, self.trials([claim]))
            return
        group = {'conditional': 'unknown', 'not checked': 'unknown'}.get(outcome, outcome)
        self.counts['%s %s' % ('broken' if broken else 'kept', group)] += 1
        if broken and outcome in ACCEPTED:
            self.find('FALSE PROOF', '`%s` is %s, and %d runs break it' % (claim.name, outcome, broken),
                      self.trials([claim]))
        if not broken and outcome == 'failed' and claim.isExact:
            self.find('WRONG REFUTATION', '`%s` holds for all inputs' % claim.name, self.trials([claim]))

    def check_inputs(self, claims, told):
        """Runs the inputs of the counterexamples. A right one is inside the `requires` and breaks the `ensures`."""
        checked = []
        for claim in claims:
            if claim.name not in told:
                continue
            message, values = told[claim.name]
            lines = self.kind.inputs(claim, values)
            if lines is None:
                continue
            if 'does not hold' not in message:
                self.find('WRONG REFUTATION', '`%s` says "%s", but the generators make no such code' % (
                    claim.name, message), self.trials([claim]))
                continue
            lines += ['put(%d)' % len(checked),
                      'put((%s) && !(%s) ? 1u32 : 0u32)' % (claim.requires, claim.ensures), 'newLine()']
            checked.append((claim, values, 'fn inputs%d() {\n%s\n}\n' % (len(checked), '\n'.join(indented(lines)))))
        if not checked:
            return
        self.counts['inputs run'] += len(checked)
        printed = self.outputs('inputs', self.inputs_program(checked), LEVELS[self.seed % 2:][:1])
        for line in (printed or '').splitlines():
            number, breaks = map(int, line.split())
            if not breaks:
                claim, values, _ = checked[number]
                self.find('WRONG REFUTATION', '`%s` is not broken by %s' % (
                    claim.name, ', '.join('%s = %s' % pair for pair in values.items())),
                    self.inputs_program([checked[number]]))

    def inputs_program(self, checked):
        text = self.kind.prelude + ''.join(claim.source + source for claim, _, source in checked)
        names = [re.match(r'fn (\w+)', source).group(1) for _, _, source in checked]
        return text + 'fn main() -> i32 {\n%s  return 0\n}\n' % ''.join('  %s()\n' % name for name in names)


class Run:
    """All batches of one call of the tool, and what they found."""

    def __init__(self, options):
        self.options, self.start = options, time.time()
        self.kinds = [options.kind] if options.kind else list(KINDS)
        self.next = {kind: options.seed for kind in self.kinds}
        self.spent = {kind: 0 for kind in self.kinds}
        self.counts = {kind: collections.Counter() for kind in self.kinds}
        self.findings, self.lock, self.error = 0, threading.Lock(), None

    def take(self):
        """The next batch: of the kind that had the least time so far. None at the end."""
        with self.lock:
            if self.error or self.findings >= self.options.most:
                return None
            if not self.options.batches and time.time() - self.start > self.options.seconds:
                return None
            left = [k for k in self.kinds
                    if not self.options.batches or self.next[k] < self.options.seed + self.options.batches]
            if not left:
                return None
            kind = min(left, key=lambda k: self.spent[k])
            seed = self.next[kind]
            self.next[kind] += 1
            self.spent[kind] += .01  # so that two workers do not start with the same kind
            return kind, seed

    def work(self):
        try:
            for kind, seed in iter(self.take, None):
                began = time.time()
                batch = Batch(self.options.silk, kind, seed).run()
                with self.lock:
                    self.spent[kind] += time.time() - began
                    self.counts[kind] += batch.counts
                    self.counts[kind]['batches'] += 1
                    for finding in batch.findings:
                        self.report(kind, seed, *finding)
        except Exception as error:
            self.error = error
            raise

    def report(self, kind, seed, what, details, program):
        self.findings += 1
        print('%s: %s (--kind %s --seed %d --batches 1, after %.1f s)' % (
            what, details, kind, seed, time.time() - self.start))
        note = ''.join('// %s\n' % line for line in ('%s: %s' % (what, details)).splitlines())
        if self.options.out:
            name = '%s-%d-%d.silk' % (kind, seed, self.findings)
            with open(os.path.join(self.options.out, name), 'w') as file:
                file.write(note + program)
            print('  written to %s' % os.path.join(self.options.out, name))
        elif self.findings <= 2:
            print(''.join('  | %s\n' % line for line in program.splitlines()))
        sys.stdout.flush()

    def table(self):
        columns = ['batches', 'contracts', 'broken failed', 'broken unknown', 'kept proved', 'kept partial',
                   'kept unknown', 'kept failed', 'inputs run', 'refused']
        print('          ' + ' '.join('%14s' % name for name in columns))
        for kind in self.kinds:
            if kind == 'cache':
                continue
            print('%-10s' % kind + ' '.join('%14d' % self.counts[kind][name] for name in columns))
        if 'cache' in self.kinds:
            counts = self.counts['cache']
            print('cache      %14d batches, %d answers compared: %s' % (
                counts['batches'], counts['answers compared'],
                ', '.join('%d %s' % (counts[key], key) for key in sorted(counts) if key.startswith('exit'))))

    def blind(self):
        """What makes the run worthless: kinds in which no contract was refuted or none was proved. In fewer than five
        batches that can be by chance, but there have to be answers."""
        out = []
        for kind in self.kinds:
            counts = self.counts[kind]
            isUseful = counts['exit 0'] if kind == 'cache' else counts['broken failed'] and counts['kept proved']
            if counts['batches'] < 5:
                isUseful = counts['contracts'] + counts['answers compared']
            if counts['batches'] and not isUseful:
                errors = [key for key in counts if key.startswith('first error')]
                out.append('%s proved or refuted nothing. %s' % (kind, errors[0][:600] if errors else ''))
        return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='the compiler to test')
    parser.add_argument('--kind', choices=list(KINDS), help='only this kind of programs')
    parser.add_argument('--seconds', type=float, default=45, help='start no batch after this time (default: 45)')
    parser.add_argument('--batches', type=int, help='stop after this many batches of each kind, not after a time')
    parser.add_argument('--seed', type=int, default=1, help='seed of the first batch of each kind (default: 1)')
    parser.add_argument('--jobs', type=int, default=os.cpu_count(), help='batches at once (default: all cores)')
    parser.add_argument('--most', type=int, default=20, help='stop after this many findings (default: 20)')
    parser.add_argument('--out', help='a folder for the programs of all findings')
    options = parser.parse_args()
    options.silk = os.path.abspath(options.silk)
    if not os.access(options.silk, os.X_OK):
        parser.error('no compiler at ' + options.silk)
    if options.out:
        os.makedirs(options.out, exist_ok=True)
    run = Run(options)
    workers = [threading.Thread(target=run.work, daemon=True) for _ in range(options.jobs)]
    for worker in workers:
        worker.start()
    for worker in workers:
        worker.join()
    if run.error:
        sys.exit(2)
    run.table()
    blind = run.blind()
    for problem in blind:
        print('NOTHING TESTED: ' + problem)
    total = sum(run.counts.values(), collections.Counter())
    print('fuzz_programs: %d batches, %d contracts, %d findings, seeds from %d, %.0f s' % (
        total['batches'], total['contracts'], run.findings, options.seed, time.time() - run.start))
    sys.exit(1 if run.findings else 2 if blind else 0)


if __name__ == '__main__':
    main()
