#!/usr/bin/env python3
"""Random contracts for `silk verify`, answered by Z3 as well.

    tools/verify/fuzz_solver.py path/to/silk [--seconds 50] [--seed 1] [--budget 600000]

Each round writes one file with 60 contracts over u8 to u128 and i8 to i128, runs `silk verify` on it once and asks Z3
about each contract. The formula for Z3 is made here, from the same random tree as the text, and not by `--smt-out`,
which writes terms that were rewritten before. So everything between the source and the answer is under test: the front
end, the lowering, the rewrite rules, the reasoner over whole words and the SAT solver.

The contracts are laws of arithmetic and tests in two forms that hold or nearly hold, bounds for a result from bounds
for the inputs, systems of small facts, free conditions, what a body gives back, and the overflow builtins. There are
no loops, calls, slices, memory or floats in them, so this says next to nothing about the executor.

A WRONG is one of these, and is shown with the contract and, if there are any, the inputs of Z3:
    proved     and Z3 has inputs that break the contract
    failed     and Z3 says that no input breaks it
    no input   Silk says that nothing satisfies `requires`, and Z3 has inputs that do
    refuted by its own run    the solver of Silk found inputs, and Silk ran them and they broke nothing. In larger
               programs that can be the executor, but here it means that the solver or a rewrite rule is wrong
    crashed    the compiler ended with a signal or a panic, or its output cannot be read
With `--out DIR` the source of each round with a WRONG is kept in DIR. With `--open FILE` the contracts that only Z3
decided are added to FILE (milliseconds of Z3, its answer, what Silk said, the contract): they show what the solver
cannot do, and are no errors. The table at the end counts the answers of both. Z3 gets `--z3-ms` for each contract, so
what it leaves open depends on the machine.
Exit status: 0 if nothing is wrong, 1 after a WRONG (it shows `--most` of them and stops).

A run is repeatable up to its length: round N of a seed always has the same contracts. Use a new seed after a change of
the solver, and also `--budget 6000000`, with which the SAT solver decides more. Needs Z3 for Python."""
import argparse, collections, os, re, sys, time
from concurrent.futures import ProcessPoolExecutor
from random import Random
import common

z3 = common.z3()
PER_FILE = 60
WIDTHS = [8, 16, 32, 64, 128]

# `text` is Silk, `formula` is for Z3. A condition has no width.
Value = collections.namedtuple('Value', 'text formula width is_signed')
Condition = collections.namedtuple('Condition', 'text formula')
Contract = collections.namedtuple('Contract', 'text need broken')


def type_name(width, is_signed): return ('i' if is_signed else 'u') + str(width)


def cast_text(text, width, is_signed):
    """Each operation is cast back to its type, as Silk computes with narrow numbers in 32 bits."""
    return '@cast<%s>(%s)' % (type_name(width, is_signed), text)


def number(v, width, is_signed):
    v &= (1 << width) - 1
    text = '0x%xu%d' % (v, width)
    return Value(cast_text(text, width, is_signed) if is_signed else text, z3.BitVecVal(v, width), width, is_signed)


def convert(x, width, is_signed):
    f = x.formula
    if width < x.width:
        f = z3.Extract(width - 1, 0, f)
    elif width > x.width:
        f = (z3.SignExt if x.is_signed else z3.ZeroExt)(width - x.width, f)
    return Value(cast_text(x.text, width, is_signed), f, width, is_signed)


def compare(op, x, y):
    p, q, is_signed = x.formula, y.formula, x.is_signed
    f = {'<': lambda: p < q if is_signed else z3.ULT(p, q), '<=': lambda: p <= q if is_signed else z3.ULE(p, q),
         '>': lambda: p > q if is_signed else z3.UGT(p, q), '>=': lambda: p >= q if is_signed else z3.UGE(p, q),
         '==': lambda: p == q, '!=': lambda: p != q}[op]()
    return Condition('(%s %s %s)' % (x.text, op, y.text), f)


def choose(test, x, y):
    return Value('(%s ? %s : %s)' % (test.text, x.text, y.text), z3.If(test.formula, x.formula, y.formula),
                 x.width, x.is_signed)


def all_of(conditions):
    return Condition(' && '.join(c.text for c in conditions), z3.And([c.formula for c in conditions]))


def overflows(op, x, y):
    """Whether the exact result of `op` does not fit, with enough room for it."""
    w, is_signed = x.width, x.is_signed
    room = 2 * w + 2 if op == '*' else w + 2
    p, q = [(z3.SignExt if is_signed else z3.ZeroExt)(room - w, v.formula) for v in (x, y)]
    result = {'+': p + q, '-': p - q, '*': p * q}[op]
    low, high = (-(1 << (w - 1)), (1 << (w - 1)) - 1) if is_signed else (0, (1 << w) - 1)
    return z3.Or(result < low, result > high)


class Maker:
    """Makes the contracts of one round."""

    def __init__(self, random):
        self.random = random

    def corner(self, w):
        """A number of `w` bits, mostly one near which rules change."""
        r = self.random
        k = r.randrange(w)
        return r.choice([0, 1, 2, 3, -1, -2, 1 << k, (1 << k) - 1, -(1 << k), 1 << (w - 1), (1 << (w - 1)) - 1,
                         r.randrange(256), r.getrandbits(w)])

    def divisor(self, y):
        """From 1 up, as division by zero, and of the least number by -1, are errors."""
        w, is_signed = y.width, y.is_signed
        if self.random.random() < .4:
            return number(self.random.choice([3, 7, 10, 16, 100]), w, is_signed)
        mask = (1 << (w - 1)) - 1 if is_signed else (1 << w) - 1
        text = cast_text('%s & %s | 1' % (y.text, number(mask, w, is_signed).text), w, is_signed)
        return Value(text, y.formula & mask | 1, w, is_signed)

    def binary(self, op, x, y, is_divisor=False):
        """`x op y`. With `is_divisor`, `y` is known to be from 1 up."""
        if op in '/%' and not is_divisor:
            y = self.divisor(y)
        w, is_signed = x.width, x.is_signed
        p, q, right = x.formula, y.formula, y.text
        if op in ('<<', '>>'):
            right, q = '(%s & %s)' % (right, number(w - 1, w, is_signed).text), q & (w - 1)
        f = {'+': lambda: p + q, '-': lambda: p - q, '*': lambda: p * q,
             '&': lambda: p & q, '|': lambda: p | q, '^': lambda: p ^ q,
             '/': lambda: p / q if is_signed else z3.UDiv(p, q),
             '%': lambda: z3.SRem(p, q) if is_signed else z3.URem(p, q),
             '<<': lambda: p << q, '>>': lambda: p >> q if is_signed else z3.LShR(p, q)}[op]()
        return Value(cast_text('%s %s %s' % (x.text, op, right), w, is_signed), f, w, is_signed)

    def rotate(self, x):
        x = convert(x, x.width, False)
        w, k = x.width, self.random.randrange(1, x.width)
        text = cast_text('(%s << %d) | (%s >> %d)' % (x.text, k, x.text, w - k), w, False)
        return Value(text, z3.RotateLeft(x.formula, k), w, False)

    def count(self, x):
        which, w = self.random.choice(['popcount', 'clz', 'ctz']), x.width
        # A choice between two narrow numbers has 32 bits, so the operand is cast as well.
        text = cast_text('@%s(%s)' % (which, cast_text(x.text, w, x.is_signed)), w, x.is_signed)
        bits = [z3.Extract(i, i, x.formula) == 1 for i in range(w)]
        if which == 'popcount':
            f = z3.BitVecVal(0, w)
            for bit in bits:
                f = f + z3.If(bit, z3.BitVecVal(1, w), z3.BitVecVal(0, w))
            return Value(text, f, w, x.is_signed)
        f = z3.BitVecVal(w, w)
        for i in range(w) if which == 'clz' else reversed(range(w)):
            f = z3.If(bits[i], z3.BitVecVal(w - 1 - i if which == 'clz' else i, w), f)
        return Value(text, f, w, x.is_signed)

    def condition(self, inputs, w, is_signed, depth):
        r = self.random
        k = r.random()
        if depth > 0 and k < .32:
            p = self.condition(inputs, w, is_signed, depth - 1)
            if k >= .25:
                return Condition('!(%s)' % p.text, z3.Not(p.formula))
            q = self.condition(inputs, w, is_signed, depth - 1)
            if r.random() < .5:
                return Condition('(%s && %s)' % (p.text, q.text), z3.And(p.formula, q.formula))
            return Condition('(%s || %s)' % (p.text, q.text), z3.Or(p.formula, q.formula))
        return compare(r.choice(['<', '<=', '>', '>=', '==', '!=']), self.value(inputs, w, is_signed, depth),
                       self.value(inputs, w, is_signed, max(0, depth - 1)))

    def value(self, inputs, w, is_signed, depth):
        """A random expression of the type, at most `depth` operations deep."""
        r = self.random
        k = r.random()
        if depth == 0 or k < .12:
            if r.random() < .3:
                return number(self.corner(w), w, is_signed)
            x = r.choice(inputs)
            return x if (x.width, x.is_signed) == (w, is_signed) else convert(x, w, is_signed)
        if k < .20:
            return convert(self.value(inputs, r.choice(WIDTHS), r.random() < .5, depth - 1), w, is_signed)
        if k < .28:
            test = self.condition(inputs, w, is_signed, depth - 1)
            return choose(test, *[self.value(inputs, w, is_signed, depth - 1) for _ in range(2)])
        x = self.value(inputs, w, is_signed, depth - 1)
        if k < .33:
            return convert(self.rotate(x), w, is_signed)
        if k < .38:
            return self.count(x)
        if k < .43:
            return Value(cast_text('~' + x.text, w, is_signed), ~x.formula, w, is_signed)
        op = r.choice('+ + - - * & | ^ / % << >>'.split())
        return self.binary(op, x, self.value(inputs, w, is_signed, depth - 1))

    # ---- The kinds of contracts. Each gives (what is required or None, what is ensured). ----

    def law(self, inputs, w, is_signed):
        """An equation that holds, or nearly: a random change breaks some of them."""
        r, b = self.random, self.binary
        x, y, z = [self.value(inputs, w, is_signed, r.choice([0, 0, 1])) for _ in range(3)]
        n, one = number(self.corner(w), w, is_signed), number(1, w, is_signed)
        minus_y = b('-', number(0, w, is_signed), y)
        if r.random() < .2:
            d = self.divisor(y)
            left, right = b('+', b('*', b('/', x, d, True), d), b('%', x, d, True)), x
        elif r.random() < .08:  # a number rounded up to a multiple, which wraps for the greatest ones
            d = self.divisor(y)
            up = b('+', b('-', x, b('%', x, d, True)), d)
            left, right = b('%', up, d, True), number(0, w, is_signed)
        else:
            left, right = r.choice([
                lambda: (b('+', x, y), b('+', b('^', x, y), b('<<', b('&', x, y), one))),
                lambda: (b('-', x, y), b('+', b('^', x, minus_y), b('<<', b('&', x, minus_y), one))),
                lambda: (b('*', x, b('+', y, z)), b('+', b('*', x, y), b('*', x, z))),
                lambda: (b('*', x, y), b('*', y, x)),
                lambda: (b('|', x, y), b('-', b('+', x, y), b('&', x, y))),
                lambda: (b('^', x, y), b('-', b('|', x, y), b('&', x, y))),
                lambda: (b('^', b('^', x, y), z), b('^', x, b('^', z, y))),
                lambda: (b('&', b('|', x, y), z), b('|', b('&', x, z), b('&', y, z))),
                lambda: (choose(compare('<', x, y), x, y), choose(compare('<=', y, x), y, x)),
                lambda: (b('-', b('+', x, n), n), x),
                lambda: (b('*', x, n), b('-', b('*', x, b('+', n, one)), x)),
                lambda: (b('<<', b('+', x, y), n), b('+', b('<<', x, n), b('<<', y, n))),
                lambda: (b('*', b('-', x, y), b('+', x, y)), b('-', b('*', x, x), b('*', y, y))),
            ])()
        if r.random() < .25:
            right = b(r.choice('+-^|'), right, number(r.choice([0, 1, 1 << (w - 1)]), w, is_signed))
        return None, compare(r.choice(['==', '==', '==', '<=', '>=']), left, right)

    def bounded(self, inputs, w, is_signed):
        """The usual shape: bounds for the inputs, a bound for the result."""
        r = self.random
        x, y = [convert(v, w, is_signed) for v in inputs[:2]]
        m, n = [r.choice([1 << r.randrange(w - 1), r.randrange(1, 1000) % (1 << (w - 1)) or 1]) for _ in range(2)]
        need = [compare('<=', x, number(m, w, is_signed)),
                compare(r.choice(['<', '<=']), y, r.choice([x, number(n, w, is_signed)]))]
        if is_signed:
            need += [compare('>=', v, number(0, w, is_signed)) for v in (x, y)]
        op = r.choice('+ - * / % & | ^ >>'.split())
        top = number({'+': m + n, '*': m * n}.get(op, m) + r.choice([-1, 0, 0, 1]), w, is_signed)
        goal = compare('<=', self.binary(op, x, y), r.choice([x, top, top]))
        if r.random() < .3:
            need.append(self.condition(inputs, w, is_signed, 1))
        return all_of(need), goal

    def tight(self, inputs, w, is_signed):
        """The greatest result for inputs between bounds, or one less, which is wrong."""
        r, b = self.random, self.binary

        def num(v): return number(v, w, is_signed)

        def bound():
            bits = r.randrange(1, (w - 1) // 2 + 1)
            return r.choice([r.randrange(1 << bits) or 1, (1 << bits) - 1])

        x, y, other = [convert(r.choice(inputs[i:]), w, is_signed) for i in (0, 1, 0)]
        m, n, off = bound(), bound(), r.choice([0, 1])
        least = r.choice([1, 1, r.randrange(1, n + 1)])
        need = [compare('>=', y, num(least)), compare('<=', y, num(n)), compare('<=', x, num(m))]
        if is_signed:
            need.append(compare('>=', x, num(0)))
        op, k = r.choice('+-**//%%%'), r.random()
        if op == '-':
            need.append(compare('<=', y, x))
        z = b(op, x, y, True)
        if op in '/%' and k < .5:  # what ties a quotient and a remainder together
            rest, product = b('%', x, y, True), b('*', b('/', x, y, True), y)
            goal = r.choice([
                compare('<', b('+', rest, num(off)), y),
                compare('<=', b('+', product, num(off)), x),
                compare('<', b('+', b('-', x, product), num(off)), y),
                compare('==', b('+', b('+', product, rest), num(off)), x)])
        elif op == '*' and k < .5:  # a greater factor gives a greater product
            need += [compare('<=', x, other), compare('<=', other, num(m))]
            goal = compare('<=', b('+', z, num(off)), b('*', other, y))
        else:
            top = {'+': m + n, '-': m - least, '*': m * n, '/': m // least, '%': min(m, n - 1)}[op] - off
            goal = compare('<=', z, num(top)) if k < .8 else compare('!=', z, num(top + 1))
        return all_of(need), goal

    def restated(self, inputs, w, is_signed):
        """The same test in two forms, or nearly the same."""
        r, b = self.random, self.binary
        x, y = [self.value(inputs, w, is_signed, r.choice([0, 0, 0, 1])) for _ in range(2)]
        n, k, small = self.corner(w), r.randrange(w), r.randrange(1, 16)
        room = min(2 * w, 128)

        def num(v): return number(v, w, is_signed)

        def flip(v): return Value(cast_text('~' + v.text, w, is_signed), ~v.formula, w, is_signed)

        def shifted(v): return b('^', convert(v, w, not is_signed), number(1 << (w - 1), w, not is_signed))

        plain, mask = convert(x, w, False), number((1 << k) - 1, w, False)
        less = number(n - 1, room, False)
        (op, p, q), second = r.choice([
            (('<', flip(x), num(n)), compare('>', x, num(~n))),
            (('<', flip(y), flip(x)), compare('<', x, y)),
            (('<', shifted(x), shifted(y)), compare('<', x, y)),
            (('<=', plain, mask), compare('==', b('>>', plain, number(k, w, False)), number(0, w, False))),
            (('<=', plain, mask), compare('==', b('&', plain, mask), plain)),
            (('<', b('/', plain, number(small, w, False), True), number(k % 8, w, False)),
             compare('<', plain, number(small * (k % 8), w, False))),
            (('==', b('-', x, y), num(n)), compare('==', x, b('+', y, num(n)))),
            (('==', b('^', x, y), num(n)), compare('==', x, b('^', y, num(n)))),
            (('<', plain, number(n, w, False)), compare('<=', convert(plain, room, False), less)),
        ])
        if r.random() < .3:
            op = {'<': '<=', '<=': '<', '==': '<='}[op]
        first = compare(op, p, q)
        return None, Condition('(%s == %s)' % (first.text, second.text), first.formula == second.formula)

    def system(self, inputs, w, is_signed):
        """Many small facts about a few numbers that share operands. About half of these allow no input."""
        r = self.random
        pool = [convert(v, w, is_signed) for v in inputs]
        top = r.choice([15, 100, 255, 1 << (w // 2)]) % (1 << (w - 1))
        facts = [compare('<=', v, number(top, w, is_signed)) for v in pool if r.random() < .8]
        if is_signed:
            facts += [compare('>=', v, number(r.choice([0, 0, -top]), w, True)) for v in pool if r.random() < .8]

        def other(numbers): return r.choice(pool) if r.random() < .7 else number(r.choice(numbers), w, is_signed)

        for _ in range(4):
            x, y = r.choice(pool), other([1, 2, 3, 4, 7, 8, 10, 16])
            if r.random() < .2:
                pool.append(choose(compare(r.choice(['<', '==', '<=']), x, y), y, r.choice(pool)))
            else:
                pool.append(self.binary(r.choice('+ - * * / % & | >>'.split()), x, y))
        for _ in range(r.randrange(3, 7)):
            op = r.choice(['<', '<', '<=', '>', '>=', '==', '!='])
            facts.append(compare(op, r.choice(pool), other([0, 1, 2, 5, top, top // 2, top * top])))
        return all_of(facts), compare(r.choice(['<', '<=', '!=']), r.choice(pool), r.choice(pool))

    def free(self, inputs, w, is_signed): return None, self.condition(inputs, w, is_signed, 3)

    # ---- Contracts about what a body gives back: (body, what is ensured) ----

    def returned(self, inputs, w, is_signed):
        r = self.random
        test = self.condition(inputs, w, is_signed, 1)
        x, y = self.value(inputs, w, is_signed, 2), self.value(inputs, w, is_signed, 1)
        whole = choose(test, x, y)
        said = self.value(inputs, w, is_signed, 1) if r.random() < .3 else whole
        result = Value('result', whole.formula, w, is_signed)
        return '{ if (%s) { return %s } return %s }' % (test.text, x.text, y.text), \
            compare(r.choice(['==', '<=', '>=']), result, said)

    def checked(self, inputs, w, is_signed):
        """`@addOverflow` and the like against the usual tests for overflow. Some of the tests are a little wrong."""
        r, b = self.random, self.binary
        op = r.choice('+-*' if w < 128 else '+-')  # a product in 256 bits is not modeled
        x, y = [self.value(inputs, w, is_signed, r.choice([0, 0, 0, 1])) for _ in range(2)]
        value, zero = b(op, x, y), number(0, w, is_signed)
        broken, room = r.random() < .3, min(2 * w, 128)
        if op == '*' or room > w and r.random() < .5:  # compute it with more room
            wide = b(op, convert(x, room, is_signed), convert(y, room, is_signed))
            test = compare('>=' if broken else '!=', wide, convert(value, room, is_signed))
        elif is_signed:  # the sign of the result is not the one it should have
            p, q = b('^', x, value if op == '+' else y), b('^', y if op == '+' else x, value)
            test = compare('<=' if broken else '<', b('&', p, q), zero)
        elif op == '+':
            test = compare('<=' if broken else '<', value, x)
        else:
            test = compare('<=' if broken else '<', x, y)
        instead = self.value(inputs, w, is_signed, 0)
        body = '{ var out: %s = 0\n  if (@%sOverflow(%s, %s, &mut out)) { return %s }\n  return out }' % (
            type_name(w, is_signed), {'+': 'add', '-': 'sub', '*': 'mul'}[op], x.text, y.text, instead.text)
        result = Value('result', z3.If(overflows(op, x, y), instead.formula, value.formula), w, is_signed)
        return body, compare('==', result, choose(test, instead, value))

    def contract(self, i):
        r = self.random
        inputs = []
        for name in 'abc'[:r.choice([2, 2, 3])]:
            w, is_signed = r.choice([8, 8, 16, 32, 32, 64, 64, 128]), r.random() < .4
            inputs.append(Value(name, z3.BitVec(name, w), w, is_signed))
        w, is_signed = r.choice(inputs)[2:]
        kind = r.choices([self.law, self.bounded, self.tight, self.restated, self.system, self.free, self.returned,
                          self.checked], [15, 6, 21, 20, 14, 8, 8, 8])[0]
        if kind == self.checked and r.random() < .4:
            w = 128  # overflow has a way of its own there
        need, body, result = None, '{}', ''
        if kind in (self.returned, self.checked):
            body, goal = kind(inputs, w, is_signed)
            result = ' -> ' + type_name(w, is_signed)
        else:
            need, goal = kind(inputs, w, is_signed)
        if need is None and r.random() < .3:
            need = self.condition(inputs, w, is_signed, 1)
        parameters = ', '.join('%s: %s' % (v.text, type_name(v.width, v.is_signed)) for v in inputs)
        text = 'fn at%d(%s)%s%s ensures { %s } %s' % (
            i, parameters, result, ' requires { %s }' % need.text if need else '', goal.text, body)
        return Contract(text, need.formula if need else z3.BoolVal(True), z3.Not(goal.formula))


def answers_of(silk, path, budget):
    """[(answer, message)] of Silk, or None and what it printed if that cannot be read."""
    run = common.verify(silk, path, '--budget', str(budget), timeout=600)
    found = {name: outcome for outcome, name in common.outcomes(run.text)}
    messages = {}
    pattern = r': (?:error|warning|note): ([^\n]*)\n(?:  [^\n]*\n)*?  in the contract of `\w+\.at(\d+)`(?=\n)'
    for message, i in re.findall(pattern, run.text):
        messages.setdefault(int(i), message)
    module = os.path.basename(path)[:-len('.silk')]
    answers = []
    for i in range(PER_FILE):
        outcome, message = found.get('%s.at%d' % (module, i)), messages.get(i, '')
        if common.crashed(run) or outcome not in ('proved', 'failed', 'unknown'):
            return None, run.text
        if message.startswith('no input'):
            outcome = 'no input'
        elif 'they did not when run' in message:
            outcome = 'refuted by its own run'
        answers.append((outcome, message))
    return answers, run.text


def round_of(job):
    """One round: (counts of answers, wrong ones as text, lines for `--open`)."""
    silk, seed, number, budget, milliseconds, out = job
    maker = Maker(Random('%d.%d' % (seed, number)))
    contracts = [maker.contract(i) for i in range(PER_FILE)]
    path = os.path.join(common.TEMP, 'r%d_%d.silk' % (seed, number))
    source = '\n'.join(c.text for c in contracts) + '\nfn main() -> i32 { return 0 }\n'
    with open(path, 'w') as f:
        f.write(source)
    answers, output = answers_of(silk, path, budget)
    os.remove(path)
    counts, wrong, still_open = collections.Counter(), [], []
    if answers is None:
        wrong.append('crashed, or its output cannot be read (round %d):\n%s\n%s' % (number, output[-3000:], source))
    for (mine, message), c in zip(answers or [], contracts):
        solver = z3.SolverFor('QF_BV')
        solver.set('timeout', milliseconds)
        solver.set('max_memory', 1000)  # in megabytes
        solver.add(c.need)
        if mine != 'no input':
            solver.add(c.broken)
        start = time.time()
        theirs = str(solver.check())
        took = (time.time() - start) * 1000
        counts[mine, theirs] += 1
        if mine == 'refuted by its own run':
            wrong.append('%s (round %d)\n  %s\n  %s, Z3 says %s' % (mine, number, c.text, message, theirs))
        elif (mine, theirs) in (('failed', 'unsat'), ('proved', 'sat'), ('no input', 'sat')):
            why = 'inputs of Z3: %s' % solver.model() if theirs == 'sat' else 'Z3 has no such input: ' + message
            wrong.append('%s (round %d)\n  %s\n  %s' % (mine, number, c.text, why))
        elif mine == 'unknown' and theirs != 'unknown':
            still_open.append('%.0f\t%s\t%s\t%s\n' % (took, theirs, message, c.text))
    if wrong and out:
        os.makedirs(out, exist_ok=True)
        with open(os.path.join(out, os.path.basename(path)), 'w') as f:
            f.write(source)
    return counts, wrong, still_open


def show_table(counts):
    theirs = ['unsat', 'sat', 'unknown']
    print('%-12s%14s%14s%14s' % ('', 'Z3: no input', 'Z3: an input', 'Z3: open'))
    for mine in ('proved', 'failed', 'no input', 'unknown'):
        print('%-12s%14d%14d%14d' % (mine, *[counts[mine, answer] for answer in theirs]))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='the compiler to test')
    parser.add_argument('--seconds', type=float, default=50, help='begin no round after this time')
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--budget', type=int, default=600000, help='`--budget` of `silk verify`')
    parser.add_argument('--z3-ms', type=int, default=300, help='time for one question, in milliseconds')
    parser.add_argument('--most', type=int, default=5, help='show this many wrong answers and stop')
    parser.add_argument('--out', help='a folder for the sources with a wrong answer')
    parser.add_argument('--open', help='a file for the contracts that only Z3 decided')
    parser.add_argument('-j', '--jobs', type=int, default=os.cpu_count())
    options = parser.parse_args()
    silk, out = os.path.abspath(options.silk), options.out and os.path.abspath(options.out)
    start, counts, wrong, rounds, running = time.time(), collections.Counter(), 0, 0, collections.deque()
    with ProcessPoolExecutor(options.jobs) as pool:
        while wrong < options.most:
            while len(running) < options.jobs and time.time() - start < options.seconds:
                job = silk, options.seed, rounds, options.budget, options.z3_ms, out
                running.append(pool.submit(round_of, job))
                rounds += 1
            if not running:
                break
            found, bad, still_open = running.popleft().result()
            counts.update(found)
            for text in bad:
                wrong += 1
                if wrong <= options.most:
                    print('WRONG after %.1f s: %s' % (time.time() - start, text), flush=True)
            if options.open and still_open:
                with open(options.open, 'a') as f:
                    f.writelines(still_open)
    show_table(counts)
    open_questions = sum(n for pair, n in counts.items() if 'unknown' in pair)
    print('fuzz_solver, seed %d, %.0f s: %d contracts, %d wrong, %d undecided by one or both' % (
        options.seed, time.time() - start, sum(counts.values()), wrong, open_questions))
    return 1 if wrong else 0


if __name__ == '__main__':
    sys.exit(main())
