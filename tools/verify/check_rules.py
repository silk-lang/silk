#!/usr/bin/env python3
"""Proves with Z3 that rewriting keeps the meaning of terms.

    tools/verify/check_rules.py path/to/silk [--seconds 40] [--seed 1] [--source compiler/src]

The solver of `silk verify` works on terms, and `compiler/src/lang/verify/term.silk` rewrites every term while it is
made. `arithmetic.silk` makes the terms for overflow checks, rotations, saturation and shifts. A wrong rule there is a
false proof, and `silk verify --smt-out` does not show it, as it writes terms that were rewritten before.

This tool builds a small program over the two files of `--source`, lets it make random terms, and reads back what became
of them. Then it asks Z3 whether each result can differ from the term as it was written, or lie outside of the bounds
that `leastOf` and `mostOf` give. So it tests the sources in `--source`. `path/to/silk` only compiles the program.

Four kinds of terms take turns: `pairs` (two operations at 8 bits), `random` (3 to 9 operations that share operands, up
to 16 bits), `named` (shapes that single rules look for) and `constants` (one operation on two numbers of up to 128
bits).
Overflow checks have a way of their own above 64 and at 128 bits. It is tested at small widths, through a copy of
`arithmetic.silk` with these two limits moved.

Each WRONG shows the term, what it became, and inputs for which the two differ, or for which a bound is wrong. With
`--out DIR` wrong questions go to DIR and undecided ones to DIR/open. The last line counts the terms, those that rewriting changed,
and those that Z3 did not decide in time. Terms that nothing changed are not asked.
Exit status: 0 if nothing is wrong, 1 after a WRONG (it shows `--most` of them and stops), 2 if the tool cannot work.

A run is repeatable up to its length: batch N of a seed always has the same terms. Needs Z3 for Python."""
import argparse, collections, os, re, sys, time
from concurrent.futures import ProcessPoolExecutor
from random import Random
import common

# How each operation is made. The place in this table is its number in the file that the program reads.
MADE = {
    'constant': 't.constant(w, low, high)', 'variable': 't.variable(w, tag)',
    'not': 't.not(x)', 'and': 't.and(x, y)', 'or': 't.or(x, y)', 'xor': 't.xor(x, y)',
    'add': 't.add(x, y)', 'sub': 't.sub(x, y)', 'mul': 't.mul(x, y)',
    'udiv': 't.udiv(x, y)', 'urem': 't.urem(x, y)', 'sdiv': 't.sdiv(x, y)', 'srem': 't.srem(x, y)',
    'shl': 't.shl(x, y)', 'lshr': 't.lshr(x, y)', 'ashr': 't.ashr(x, y)',
    'eq': 't.eq(x, y)', 'ne': 't.ne(x, y)', 'ult': 't.ult(x, y)', 'ule': 't.ule(x, y)', 'ugt': 't.ugt(x, y)',
    'uge': 't.uge(x, y)', 'slt': 't.slt(x, y)', 'sle': 't.sle(x, y)', 'sgt': 't.sgt(x, y)', 'sge': 't.sge(x, y)',
    'implies': 't.implies(x, y)', 'ite': 't.ite(x, y, z)', 'extract': 't.extract(x, from, w)',
    'concat': 't.concat(x, y)', 'zext': 't.zext(x, w)', 'sext': 't.sext(x, w)',
    'popcount': 't.popcount(x)', 'clz': 't.clz(x)', 'ctz': 't.ctz(x)',
    'rotateLeft': 'A.rotate(t, x, y, true)', 'rotateRight': 'A.rotate(t, x, y, false)',
    'addSatU': 'A.saturate(t, .Add, x, y, false)', 'subSatU': 'A.saturate(t, .Sub, x, y, false)',
    'addSatS': 'A.saturate(t, .Add, x, y, true)', 'subSatS': 'A.saturate(t, .Sub, x, y, true)',
    'dividesU': 'A.divides(t, .UDiv, x, y)', 'dividesS': 'A.divides(t, .SDiv, x, y)',
    'mulHiU': 'A.binary(t, .UMulHi, x, y)', 'mulHiS': 'A.binary(t, .SMulHi, x, y)',
    'shlBy': 'A.binary(t, .Shl, x, y)', 'lshrBy': 'A.binary(t, .LShr, x, y)', 'ashrBy': 'A.binary(t, .AShr, x, y)',
    'minS': 'A.extreme(t, .SignedMinimum, x, y)', 'maxS': 'A.extreme(t, .SignedMaximum, x, y)',
    'minU': 'A.extreme(t, .UnsignedMinimum, x, y)', 'maxU': 'A.extreme(t, .UnsignedMaximum, x, y)',
    'addWrapsU': 'wraps(t, .Add, x, y, false)', 'addWrapsS': 'wraps(t, .Add, x, y, true)',
    'subWrapsU': 'wraps(t, .Sub, x, y, false)', 'subWrapsS': 'wraps(t, .Sub, x, y, true)',
    'mulWrapsU': 'wraps(t, .Mul, x, y, false)', 'mulWrapsS': 'wraps(t, .Mul, x, y, true)',
    'wideAddWrapsU': 'wideWraps(t, .Add, x, y, false)', 'wideAddWrapsS': 'wideWraps(t, .Add, x, y, true)',
    'wideSubWrapsU': 'wideWraps(t, .Sub, x, y, false)', 'wideSubWrapsS': 'wideWraps(t, .Sub, x, y, true)',
    'wideMulWrapsU': 'wideWraps(t, .Mul, x, y, false)',
}
CODES = {name: code for code, name in enumerate(MADE)}
UNARY = ['not', 'popcount', 'clz', 'ctz']
BINARY = 'and or xor add sub mul udiv urem sdiv srem shl lshr ashr'.split()
COMPARE = 'eq ne ult ule ugt uge slt sle sgt sge'.split()
WORDS = [op for op in MADE if re.match('rotate|...Sat|mulHi|.*shrBy|shlBy|min|max', op)]  # of arithmetic.silk
FLAGS = [op for op in MADE if 'Wraps' in op or op.startswith('divides')]
TESTS = {*COMPARE, *FLAGS, 'implies'}  # these give one bit

HARNESS = '''// Reads "rules.txt": each line is a list of steps of 8 numbers: code width a b c from low high.
// Prints every term below the last one of each line, and the last one with its bounds.
import backend.ssa_function { Binary }
import driver.heap { Heap }
import lang.verify.arithmetic as A
import lang.verify.term { NONE, Op, TermMap, Terms, arityOf }
import std.collections.bytes { ByteBuf }
import std.collections.vec { Vec }
import std.fs as fs
import std.io as io
import std.mem.allocator { AllocRef }
import std.mem.layout { AllocError }
import wide_arithmetic as Wide

fn wraps(t: &mut Terms, op: Binary, x: u32, y: u32, isSigned: bool) -> Result<u32, AllocError> {
  const made = try A.overflow(t, op, x, y, isSigned)
  return .Ok(made.overflow)
}

fn wideWraps(t: &mut Terms, op: Binary, x: u32, y: u32, isSigned: bool) -> Result<u32, AllocError> {
  const made = try Wide.overflow(t, op, x, y, isSigned)
  return .Ok(made.overflow)
}

fn make(t: &mut Terms, ids: &[u32], s: &[8]u64) -> Result<u32, AllocError> {
  const w = @cast<u32>(s[1])
  const from = @cast<u32>(s[5])
  const low = s[6]
  const high = s[7]
  const tag = @cast<u32>(ids.len)
  const isLeaf = s[0] < 2
  const x = isLeaf ? 0 : ids[@cast<usize>(s[2])]
  const y = isLeaf ? 0 : ids[@cast<usize>(s[3])]
  const z = isLeaf ? 0 : ids[@cast<usize>(s[4])]
  return match @cast<u32>(s[0]) {
ARMS
    _ => .Ok(x),
  }
}

fn nameOf(op: Op) -> str<'static> {
  return match op {
    .Constant => "constant", .Variable => "variable", .Not => "not", .And => "and", .Or => "or", .Xor => "xor",
    .Add => "add", .Sub => "sub", .Mul => "mul", .Udiv => "udiv", .Urem => "urem",
    .Shl => "shl", .Lshr => "lshr", .Ashr => "ashr", .Eq => "eq", .Ult => "ult", .Slt => "slt", .Ite => "ite",
    .Extract => "extract", .Concat => "concat", .Zext => "zext", .Sext => "sext",
    .Popcount => "popcount", .Clz => "clz", .Ctz => "ctz",
  }
}

fn number(out: &mut ByteBuf, v: u64) -> Result<bool, AllocError> {
  try out.pushStr(" ")
  return out.pushU64(v)
}

fn wide(out: &mut ByteBuf, v: u128) -> Result<bool, AllocError> {
  try number(out, @cast<u64>(v))
  return number(out, @cast<u64>(v >> 64))
}

fn print(a: AllocRef, out: &mut ByteBuf, terms: &Terms, root: u32) -> Result<bool, AllocError> {
  var seen = TermMap<bool>.new(a)
  var pending = Vec<u32>.new(a)
  try pending.push(root)
  while let .Some(t) = pending.pop() {
    if (seen.find(t) != NONE) { continue }
    try seen.add(t, true)
    const n = terms.node(t)
    const arity = arityOf(n.op)
    try out.pushStr(nameOf(n.op))
    try number(out, t)
    try number(out, n.width)
    if (n.op == .Constant) { try wide(out, terms.constValue(t)) }
    else {
      try number(out, n.a)
      try number(out, n.b)
      try number(out, n.c)
    }
    try out.pushStr("\\n")
    if (arity > 0) { try pending.push(n.a) }
    if (arity > 1) { try pending.push(n.b) }
    if (arity > 2) { try pending.push(n.c) }
  }
  try out.pushStr("root")
  try number(out, root)
  try number(out, terms.widthOf(root))
  try wide(out, terms.leastOf(root, 3))
  try wide(out, terms.mostOf(root, 3))
  return out.pushStr("\\n")
}

fn run(a: AllocRef, path: str) -> Result<bool, AllocError> {
  const text = match fs.readFile(a, path) { .Ok(found) => found, .Err(_) => { return .Ok(false) } }
  var terms = try Terms.new(a)
  var ids = Vec<u32>.new(a)
  var out = ByteBuf.new(a)
  var s: [8]u64 = {}
  var at = 0usize
  var value: u64 = 0
  const bytes = text.asBytes()
  for (var i = 0usize; i < bytes.len; i++) {
    const c = bytes[i]
    if (c >= '0' && c <= '9') {
      value = value * 10 + @cast<u64>(c - '0')
      continue
    }
    s[at] = value
    value = 0
    at++
    if (at == 8) {
      const id = try make(&mut terms, ids.asSlice(), &s)
      try ids.push(id)
      at = 0
    }
    if (c == '\\n') {
      try print(a, &mut out, &terms, *ids.at(ids.len() - 1))
      ids.clear()
      _ = try terms.clear()
    }
  }
  io.writeStdout(out.asBytes())
  return .Ok(true)
}

pub fn main() -> i32 {
  var heap = Heap.new()
  const a = unsafe { AllocRef.from(&mut heap) }
  match run(a, "rules.txt") {
    .Ok(isRead) => { return isRead ? 0 : 1 },
    .Err(_) => { return 2 },
  }
}
'''


def build_harness(silk, source):
    """Builds the program in a folder that links to `source`, so that nothing is copied or changed there."""
    root = os.path.join(common.TEMP, 'rules')
    os.mkdir(root)
    for entry in os.listdir(source):
        os.symlink(os.path.join(source, entry), os.path.join(root, entry))
    with open(os.path.join(source, 'lang/verify/arithmetic.silk')) as f:
        text = f.read()
    limits = {'if (w > 64) {': 'if (w > 0) {', 'if (w < 128) {': 'if (w < 1) {'}
    if any(text.count(limit) != 1 for limit in limits):
        print('note: `overflow` in arithmetic.silk has other limits than this tool knows, so what it does for wide '
              'numbers is not tested. Change `limits` in build_harness.')
    for limit, moved in limits.items():
        text = text.replace(limit, moved)
    with open(os.path.join(root, 'wide_arithmetic.silk'), 'w') as f:
        f.write(text)
    arms = '\n'.join('    %d => %s,' % (CODES[name], how) for name, how in MADE.items())
    path = os.path.join(root, 'check_rules.silk')
    with open(path, 'w') as f:
        f.write(HARNESS.replace('ARMS', arms))
    exe = os.path.join(common.TEMP, 'check_rules')
    made = common.build(silk, path, exe, '-O1', timeout=600)
    if made.code != 0:
        print('cannot build the program over %s:\n%s' % (source, made.text[:3000]))
        sys.exit(2)
    return exe


# ---- The meaning of each operation in SMT-LIB. A test gives a vector of one bit. ----

SAME_NAME = {op: 'bv' + op for op in ['not', *BINARY]}
TEST_NAME = {'eq': '=', 'ne': 'distinct', **{op: 'bv' + op for op in COMPARE[2:]}}
MODULO = {'shlBy': 'bvshl', 'lshrBy': 'bvlshr', 'ashrBy': 'bvashr'}


def ones(w): return (1 << w) - 1


def literal(v, w): return '#b' + format(v & ones(w), '0%db' % w)


def flag(test): return '(ite %s #b1 #b0)' % test


def extend(t, by, is_signed): return '((_ %s_extend %d) %s)' % ('sign' if is_signed else 'zero', by, t)


def exact(op, x, y, w, is_signed):
    """The result of `op` with room for all of it: (term, whether it is too small, whether it is too large)."""
    room = 2 * w + 2 if op == 'mul' else w + 2
    t = '(bv%s %s %s)' % (op, extend(x, room - w, is_signed), extend(y, room - w, is_signed))
    low, high = (-(1 << (w - 1)), ones(w - 1)) if is_signed else (0, ones(w))
    return t, '(bvslt %s %s)' % (t, literal(low, room)), '(bvsgt %s %s)' % (t, literal(high, room))


def meaning(op, w, args, widths, low):
    """`op` with a result of `w` bits, over the names `args`, as SMT-LIB. `low` is the first bit of an extract."""
    x, y = args[0], args[1] if len(args) > 1 else None
    xw = widths[0]
    is_signed = op.endswith('S')
    if op in SAME_NAME:
        return '(%s %s)' % (SAME_NAME[op], ' '.join(args))
    if op in TEST_NAME:
        return flag('(%s %s %s)' % (TEST_NAME[op], x, y))
    if op == 'implies':
        return '(bvor (bvnot %s) %s)' % (x, y)
    if op == 'ite':
        return '(ite (= %s #b1) %s %s)' % tuple(args)
    if op == 'extract':
        return '((_ extract %d %d) %s)' % (low + w - 1, low, x)
    if op == 'concat':
        return '(concat %s %s)' % (x, y)
    if op in ('zext', 'sext'):
        return extend(x, w - xw, op == 'sext')
    if op in ('popcount', 'clz', 'ctz'):
        bits = ['(= ((_ extract %d %d) %s) #b1)' % (i, i, x) for i in range(w)]
        if op == 'popcount':
            ones_of = ['(ite %s %s %s)' % (bit, literal(1, w), literal(0, w)) for bit in bits]
            return '(bvadd %s %s)' % (literal(0, w), ' '.join(ones_of))
        t = literal(w, w)
        for i in range(w) if op == 'clz' else reversed(range(w)):
            t = '(ite %s %s %s)' % (bits[i], literal(w - 1 - i if op == 'clz' else i, w), t)
        return t
    if op.startswith('rotate'):
        t = x
        for k in range(1, w):
            turned = '((_ rotate_%s %d) %s)' % (op[6:].lower(), k, x)
            t = '(ite (= (bvurem %s %s) %s) %s %s)' % (y, literal(w, w), literal(k, w), turned, t)
        return t
    if op in MODULO:
        return '(%s %s (bvurem %s %s))' % (MODULO[op], x, y, literal(w, w))
    if op.startswith('divides'):
        fits = '(distinct %s %s)' % (y, literal(0, xw))
        least = '(and (= %s %s) (= %s %s))' % (x, literal(1 << (xw - 1), xw), y, literal(-1, xw))
        return flag('(and %s (not %s))' % (fits, least) if is_signed else fits)
    if op.startswith('mulHi'):
        product = '(bvmul %s %s)' % (extend(x, xw, is_signed), extend(y, xw, is_signed))
        return '((_ extract %d %d) %s)' % (2 * xw - 1, xw, product)
    if op[:3] in ('min', 'max'):
        test = '(bv%s %s %s)' % ('slt' if is_signed else 'ult', x, y)
        return '(ite %s %s %s)' % ((test, x, y) if op[:3] == 'min' else (test, y, x))
    kind = re.search('add|sub|mul', op.lower())[0]
    t, below, above = exact(kind, x, y, xw, is_signed)
    if 'Wraps' in op:
        return flag('(or %s %s)' % (below, above))
    low, high = (1 << (w - 1), ones(w - 1)) if is_signed else (0, ones(w))  # what is left are the `Sat`
    return '(ite %s %s (ite %s %s ((_ extract %d 0) %s)))' % (below, literal(low, w), above, literal(high, w), w - 1, t)


# ---- Random terms ----

Step = collections.namedtuple('Step', 'op width args low value')


class Trial:
    """A term as a list of steps. Operands are the numbers of earlier steps. The last step is the term."""

    def __init__(self, random):
        self.steps, self.random = [], random

    def width(self, i): return self.steps[i].width

    def add(self, op, width, *args, low=0, value=0):
        self.steps.append(Step(op, width, args, low, value & ones(width)))
        return len(self.steps) - 1

    def variable(self, width): return self.add('variable', width)
    def constant(self, value, width): return self.add('constant', width, value=value)
    def extract(self, i, low, width): return self.add('extract', width, i, low=low)
    def choose(self, condition, i, j): return self.add('ite', self.width(i), condition, i, j)

    def apply(self, op, *args):
        """For operations that keep the width of the first operand, or give one bit."""
        return self.add(op, 1 if op in TESTS else self.width(args[0]), *args)

    def extend(self, i, width): return self.add(self.random.choice(['zext', 'sext']), width, i)

    def line(self):
        """The steps as the program reads them."""
        numbers = []
        for s in self.steps:
            numbers += [CODES[s.op], s.width, *(list(s.args) + [0, 0, 0])[:3], s.low, s.value & ones(64), s.value >> 64]
        return ' '.join(map(str, numbers)) + '\n'


def corner(random, w):
    """A number of `w` bits, mostly one near which rules change."""
    k = random.randrange(w)
    return random.choice([0, 1, 2, 3, -1, -2, 1 << k, (1 << k) - 1, -(1 << k), 1 << (w - 1), (1 << (w - 1)) - 1,
                          random.getrandbits(w)])


def pairs(random):
    """Two operations at 8 bits over three variables and a few numbers."""
    t, w = Trial(random), 8
    x, y, z = [t.variable(w) for _ in range(3)]
    numbers = [0, 1, 2, 3, 16, 15, 240, 127, 128, 254, 255, 24, 85]
    ops = [*UNARY, *BINARY, *COMPARE, *WORDS, *FLAGS, 'cut', 'join', 'choose']

    def leaf(variables):
        return random.choice(variables) if random.random() < .5 else t.constant(random.choice(numbers), w)

    def do(op, p, q):
        if op == 'cut':
            low, width = random.choice([(0, 3), (1, 7), (4, 4), (7, 1)])
            return t.extend(t.extract(p, low, width), w)
        if op == 'join':
            return t.add('concat', w, t.extract(p, 2, 3), t.extract(q, 1, 5))
        if op == 'choose':
            return t.choose(t.apply(random.choice(['ult', 'eq']), x, y), p, q)
        if op in UNARY:
            return t.apply(op, p)
        r = t.apply(op, p, q)
        return t.add('zext', w, r) if t.width(r) == 1 else r

    inner = [x, leaf([x, y])]
    random.shuffle(inner)
    first = do(random.choice(ops), *inner)
    outer = [first, leaf([x, y, z])]
    random.shuffle(outer)
    op = random.choice(ops)
    do(op, *([first, first] if op in UNARY or op == 'cut' else outer))
    return t


GROUPS = [group.split() for group in (  # operations that rules combine
    'ult eq and not', 'urem add sub ite', 'concat ult eq or', 'add sub mul eq', 'udiv mul add add', 'udiv urem mul sub',
    'ite ite add eq', 'ite slt ult sub', 'extract concat xor or', 'shl lshr or extract', 'sext zext slt extract',
    'ashr sext sdiv srem', 'mul zext udiv eq', 'and lshr shl xor', 'implies and or ite', 'extract udiv mul zext')]


def mixed(random):
    """3 to 9 operations that share operands."""
    t, w = Trial(random), random.choice([8, 8, 8, 7, 5, 4, 2, 3, 9, 12, 16])
    widths = [w, random.choice([1, 2, 3, 4, 5, 8, 9, 16, w])]
    for i in range(3):
        t.variable(widths[i // 2])
    anything = [*UNARY, *BINARY * 2, *COMPARE, *WORDS, *FLAGS,
                *'ite ite extract concat zext sext implies'.split()]
    ops = random.choice(GROUPS) if random.random() < .6 else [random.choice(anything) for _ in range(4)]

    def operand(w):
        n = len(t.steps)
        if random.random() < .28:
            return t.constant(corner(random, w), w)
        for _ in range(8):
            i = n - 1 - random.randrange(min(n, 3)) if random.random() < .5 else random.randrange(n)
            if random.random() < .4 and t.steps[i].args:  # an operand of an operand is there twice then
                i = random.choice(t.steps[i].args)
            if t.width(i) == w:
                return i
        has = t.width(i)
        if has > w:
            return t.extract(i, random.choice([0, has - w, random.randrange(has - w + 1)]), w)
        return t.extend(i, w)

    for _ in range(random.randrange(3, 10)):
        op, w = random.choice(ops), random.choice(widths)
        if op == 'ite':
            t.add('ite', w, operand(1), operand(w), operand(w))
        elif op == 'extract':
            i = len(t.steps) - 1
            if t.width(i) > 1:
                k = random.randrange(1, t.width(i))
                room = t.width(i) - k
                t.extract(i, random.choice([0, room, random.randrange(room + 1)]), k)
        elif op == 'concat':
            if w > 1:
                k = random.randrange(1, w)
                t.add('concat', w, operand(w - k), operand(k))
        elif op in ('zext', 'sext'):
            t.add(op, w, operand(random.randrange(1, w + 1)))
        elif op == 'implies':
            t.add('implies', 1, operand(1), operand(1))
        elif op in UNARY:
            t.apply(op, operand(w))
        elif w > 1 or op in BINARY or op in COMPARE:
            t.apply(op, operand(w), operand(w))
    return t


class Shapes:
    """Terms that single rules look for and that random ones rarely are. Each method after `near` makes one."""

    def __init__(self, random, is_hard):
        t = self.t = Trial(random)
        self.random, self.do = random, t.apply
        self.w = w = random.choice([3, 4, 5] if is_hard else [8, 8, 7, 5, 6])
        self.wide = w + random.choice([1, 2] if is_hard else [1, 3, w])
        self.x, self.y, self.z = self.words = [t.variable(w) for _ in range(3)]
        self.b, self.c = [t.variable(1) for _ in range(2)]
        self.u, self.v = [t.variable(self.wide) for _ in range(2)]

    def number(self, value=None, w=None):
        w = w or self.w
        return self.t.constant(corner(self.random, w) if value is None else value, w)

    def some(self): return self.random.choice(self.words) if self.random.random() < .7 else self.number()
    def maybe_not(self, i): return self.do('not', i) if self.random.random() < .5 else i
    def pick(self, ops): return self.random.choice(ops.split())

    def condition(self):
        test = self.pick('b c ult eq slt')
        return getattr(self, test) if len(test) == 1 else self.do(test, self.some(), self.some())

    def near(self, i):
        """`i`, or sometimes one or two more or less."""
        if self.random.random() > .3:
            return i
        return self.do(self.pick('add sub'), i, self.number(self.random.choice([0, 1, 2, -1]), self.t.width(i)))

    def swapped_choices(self):
        test, p, q = self.condition(), self.some(), self.some()
        first, second = self.t.choose(test, p, q), self.t.choose(test, q, self.near(p))
        r = self.do(self.pick('add sub'), self.do(self.pick('add add sub'), first, second), self.some())
        if self.random.random() < .5:
            self.do('eq', r, self.do('add', p, self.some()))

    def cut_quotient(self):
        quotient = self.do(self.pick('udiv sdiv'), self.u, self.v)
        first = self.near(self.t.extract(quotient, 0, self.w))
        self.near(self.do('mul', first, self.t.extract(self.v, 0, self.w)))

    def widened_quotient(self):
        # A negation before the extension and one after it differ in the high bits.
        def widen(x): return self.t.add('zext', self.wide, x)
        d = self.y
        minus = self.do('sub', self.number(0), d)
        q = self.do('udiv', self.x, d)
        factor = self.random.choice([widen(d), widen(minus), self.do('sub', self.number(0, self.wide), widen(d))])
        self.do('mul', widen(q), factor)

    def rounded(self):
        down = self.do('sub', self.u, self.do('urem', self.u, self.v))
        up = self.do('add', down, self.v)
        r = self.t.choose(self.condition(), down, up) if self.random.random() < .5 else up
        self.do(self.pick('urem udiv sdiv'), self.near(r), self.v)

    def flags(self):
        test = self.condition()
        choice = self.maybe_not(self.t.choose(test, self.condition(), self.condition()))
        r = self.do(self.pick('and or implies'), self.maybe_not(test), choice)
        if self.random.random() < .5:
            self.do(self.pick('and or xor'), r, self.maybe_not(self.condition()))

    def ranges(self):
        sides = []
        for _ in range(2):
            test = [self.maybe_not(self.x), self.number()]
            if self.random.random() < .3:
                test.reverse()
            sides.append(self.maybe_not(self.do(self.pick('eq ult ule'), *test)))
        self.do(self.pick('and or implies'), *sides)

    def joined_comparison(self):
        def side():
            high = self.t.extract(self.random.choice([self.y, self.z]), 0, 2) if self.random.random() < .7 \
                else self.number(w=2)
            return self.t.add('concat', self.w + 2, high, self.some())
        self.do(self.random.choice(COMPARE), side(), side())

    def extended_comparison(self):
        p, q = self.random.choice([self.x, self.u]), self.random.choice([self.y, self.v, self.x])
        p, q = [self.t.add(self.pick('sext sext zext'), self.wide + 1, i) for i in (p, q)]
        self.do(self.random.choice(COMPARE), p, q)

    def opposite_arms(self):
        test, p = self.condition(), self.condition()
        self.do('xor', self.t.choose(test, p, self.do('not', p)), self.condition())

    def powers(self):
        power = self.do('shl', self.number(1), self.some())
        self.do(self.pick('and urem udiv sub lshr mul'), self.some(), self.near(power))

    def products(self):
        left = self.random.choice([self.do('mul', self.x, self.number()), self.x, self.do('not', self.x)])
        right = self.random.choice([self.do('mul', self.y, self.number()), self.y,
                                    self.do('sub', self.number(), self.y)])
        r = self.do('mul', self.near(left), self.near(right))
        self.do(self.pick('add sub eq'), r, self.do('mul', self.x, self.near(self.y)))

    def pieces(self):
        t, r = self.t, self.random
        word = r.choice([self.x, self.u, self.do('xor', self.x, self.y)])
        n = t.width(word)
        cut = r.randrange(1, n)
        top = r.randrange(1, cut + 1)
        low = r.randrange(top)
        joined = t.add('concat', n - cut + top - low, t.extract(word, cut, n - cut), t.extract(word, low, top - low))
        if r.random() < .5 and t.width(joined) < 20:
            t.add('concat', t.width(joined) + 3, joined, t.extract(r.choice([self.y, self.x]), 0, 3))

    def long_sum(self):
        t, r, do = self.t, self.random, self.do
        x, y, z = self.words
        parts = [t.extract(i, low, self.w) for i in (self.u, self.v) for low in range(self.wide - self.w + 1)]
        parts += [x, y, z, do('xor', x, y), do('and', x, z), do('or', y, z), do('lshr', x, y), do('lshr', y, z)]
        r.shuffle(parts)
        total = parts[0]
        for part in parts[1:12] + parts[:r.randrange(12)]:
            total = do(self.pick('add sub'), total, part)
        do(self.pick('add sub eq mul'), total, r.choice(parts))

    def widened_sum(self):
        def wide(i): return self.t.add('zext', self.wide, i)
        x, y, k = self.x, self.y, self.u
        lhs = self.do('mul', wide(self.do('add', x, y)), k)
        rhs = self.do('add', self.do('mul', wide(x), k), self.do('mul', wide(y), self.near(k)))
        self.do('eq', lhs, rhs)

    def cancelled_products(self):
        x, y, k = self.words
        lhs = self.do('mul', self.do('add', x, y), k)
        rhs = self.do('add', self.do('mul', x, k), self.do('mul', y, self.near(k)))
        self.do('eq', self.do('sub', lhs, rhs), self.near(self.number(0)))

    def upper_product(self):
        w = self.w
        p = self.t.add('zext', w * 2, self.x)
        q = self.t.add('zext', w * 2, self.y)
        cut = self.random.choice([w, w, w - 1])
        high = self.t.extract(self.do('mul', p, self.near(q)), cut, w)
        self.do('ult', self.x, high)

    def signed_fill(self):
        w = self.w
        sign = self.t.extract(self.x, self.random.choice([w - 1, w - 1, w - 2]), 1)
        high = self.near(self.number(-1, self.wide - w))
        filled = self.t.add('concat', self.wide, high, self.x)
        self.t.choose(sign, filled, self.t.add('zext', self.wide, self.x))

    def rotated_count(self):
        k = self.t.variable(3)
        other = self.near(self.do('sub', self.number(0, 3), k))
        x = self.t.variable(8)
        left = self.do('shl', x, self.t.add('zext', 8, k))
        right = self.do('lshr', x, self.t.add('zext', 8, other))
        word = self.do('or', left, right)
        self.do('popcount', self.random.choice([word, self.t.choose(self.b, x, word)]))

    def parity(self):
        bits = [self.t.extract(self.x, i, 1) for i in range(self.w)]
        self.random.shuffle(bits)
        parity = bits.pop()
        if self.random.random() < .3:
            bits.pop()
        for bit in bits:
            parity = self.do('xor', parity, bit)
        count = self.t.extract(self.do('popcount', self.x), 0, 1)
        self.do('xor', count, parity)

    def signed_division(self):
        q = self.t.extract(self.y, 0, self.random.randrange(1, self.w + 1))
        a, b = [self.t.add('sext', 33, i) for i in (self.x, q)]
        self.do(self.pick('sdiv srem'), a, b)

    def narrow_division(self):
        n = 2 * self.w
        p, q = [self.near(self.t.extend(i, n)) for i in (self.x, self.y)]
        r = self.do(self.pick('udiv urem sdiv srem mul ult slt'), p, q)
        if self.t.width(r) == n and self.random.random() < .5:
            self.t.extract(r, 0, self.w)


HARD = [Shapes.cut_quotient, Shapes.widened_quotient, Shapes.rounded, Shapes.powers, Shapes.products, Shapes.narrow_division,
        Shapes.widened_sum, Shapes.cancelled_products, Shapes.upper_product, Shapes.signed_division]
EASY = [Shapes.swapped_choices, Shapes.flags, Shapes.ranges, Shapes.joined_comparison, Shapes.extended_comparison,
        Shapes.opposite_arms, Shapes.pieces, Shapes.long_sum, Shapes.signed_fill, Shapes.rotated_count, Shapes.parity]


def named(random):
    shape = random.choice(HARD + EASY)
    made = Shapes(random, shape in HARD)
    shape(made)
    return made.t


def constants(random):
    """One operation on two numbers of up to 128 bits."""
    t, w = Trial(random), random.randrange(2, 129)
    x, y = [t.constant(corner(random, w), w) for _ in range(2)]
    op = random.choice(BINARY * 2 + UNARY + COMPARE)
    t.apply(op, *([x] if op in UNARY else [x, y]))
    return t


KINDS = {'pairs': pairs, 'random': mixed, 'named': named, 'constants': constants}


# ---- Questions ----

class Side:
    """One of the two forms of a term: names, widths, definitions, and the term as one readable expression."""

    def __init__(self):
        self.name, self.width, self.text, self.definitions = {}, {}, {}, []

    def add(self, i, op, width, args, low, value, prefix):
        self.width[i] = width
        if op == 'constant':
            self.name[i], self.text[i] = literal(value, width), '%d:%d' % (value, width)
        elif op == 'variable':
            self.name[i] = self.text[i] = 'v%d' % value
        else:
            self.name[i] = '%s%d' % (prefix, i)
            body = meaning(op, width, [self.name[a] for a in args], [self.width[a] for a in args], low)
            self.definitions.append('(define-fun %s () (_ BitVec %d) %s)' % (self.name[i], width, body))
            shown = ', '.join(self.text[a] for a in args) + (', from %d' % low if op == 'extract' else '')
            text = '%s:%d(%s)' % (op, width, shown)
            self.text[i] = text if len(text) < 3000 else '...'


def written(trial):
    """The term as the steps say, which is what it has to mean."""
    side = Side()
    for i, s in enumerate(trial.steps):
        side.add(i, s.op, s.width, s.args, s.low, i if s.op == 'variable' else s.value, 'r')
    return side


def rewritten(lines):
    """What the program printed for one term: (its side, number of the root, least value, greatest value)."""
    side, nodes = Side(), []
    for line in lines[:-1]:
        op, *numbers = line.split()
        nodes.append((op, [int(n) for n in numbers]))
    for op, (i, width, *rest) in sorted(nodes, key=lambda node: node[1][0]):  # operands have lower numbers
        if op in ('constant', 'variable'):
            side.add(i, op, width, (), 0, rest[0] | rest[1] << 64 if op == 'constant' else rest[0], 't')
        else:
            arity = 3 if op == 'ite' else 1 if op in (*UNARY, 'extract', 'zext', 'sext') else 2
            side.add(i, op, width, rest[:arity], rest[1], 0, 't')
    root, _, low, low_high, high, high_high = [int(n) for n in lines[-1].split()[1:]]
    return side, root, low | low_high << 64, high | high_high << 64


def question(trial, lines):
    """(SMT-LIB text that is `sat` if rewriting was wrong, description), or None if nothing was rewritten."""
    before, last = written(trial), len(trial.steps) - 1
    after, root, least, most = rewritten(lines)
    w = before.width[last]
    if after.width[root] != w:
        return '(assert true)', '%s\n  has another width: %s' % (before.text[last], after.text[root])
    if before.text[last] == after.text[root] != '...' and (least, most) == (0, ones(w)):
        return None
    variables = ['(declare-const v%d (_ BitVec %d))' % (i, s.width) for i, s in enumerate(trial.steps)
                 if s.op == 'variable']
    results = ['(declare-const %s (_ BitVec %d))\n(assert (= %s %s))' % (name, w, name, value)
               for name, value in (('written', before.name[last]), ('rewritten', after.name[root]))]
    wrong = '(assert (or (distinct written rewritten) (bvult rewritten %s) (bvugt rewritten %s)))' % (
        literal(least, w), literal(most, w))
    text = '\n'.join(variables + before.definitions + after.definitions + results + [wrong])
    shown = '%s\n  became %s\n  with bounds %d to %d' % (before.text[last], after.text[root], least, most)
    return text, shown


def ask(text, milliseconds):
    """What Z3 answers, and the inputs if it is `sat`."""
    z3 = common.z3()
    solver = z3.SolverFor('QF_BV')
    solver.set('timeout', milliseconds)
    solver.set('max_memory', 1000)  # in megabytes
    solver.from_string(text)
    answer = str(solver.check())
    values = ''
    if answer == 'sat':
        model = solver.model()
        found = sorted((d.name(), model[d]) for d in model.decls() if re.fullmatch(r'v\d+|written|rewritten', d.name()))
        values = ', '.join('%s = %s' % pair for pair in found)
    return answer, values


def batch(job):
    """Makes, rewrites and asks the terms of one batch: (kind, number of terms, answers, wrong ones)."""
    exe, kind, seed, count, milliseconds, out = job
    source = Random('%s %s' % (kind, seed))
    trials = []
    while len(trials) < count:
        trial = KINDS[kind](source)
        if trial.steps[-1].args:
            trials.append(trial)
    folder = os.path.join(common.TEMP, 'batch-%s-%s' % (kind, seed))
    os.mkdir(folder)
    with open(os.path.join(folder, 'rules.txt'), 'w') as f:
        f.writelines(t.line() for t in trials)
    run = common.start([exe], 120, cwd=folder)
    os.remove(os.path.join(folder, 'rules.txt'))
    os.rmdir(folder)
    blocks = [block.split('\n') for block in re.findall(r'(?:^(?!root).*\n)*^root.*$', run.text, flags=re.M)]
    if run.code != 0 or len(blocks) != len(trials):
        message = 'the program ended with %s after %d of %d terms: %s' % (run.code, len(blocks), count, run.text[-500:])
        return kind, 0, {}, [(message, '', '')]
    answers, wrong, seen = collections.Counter(), [], set()
    for index, (trial, lines) in enumerate(zip(trials, blocks)):
        asked = question(trial, lines)
        if asked is None or asked[0] in seen:
            continue
        text, shown = asked
        seen.add(text)
        answer, values = ask(text, milliseconds)
        answers[answer] += 1
        if answer == 'sat':
            wrong.append((shown, values, text))
        elif answer == 'unknown' and out:
            # Seed and index identify the exact input even in a parallel run.
            folder = os.path.join(out, 'open')
            os.makedirs(folder, exist_ok=True)
            with open(os.path.join(folder, f'{kind}-{seed}-{index}.smt2'), 'w') as f:
                f.write('; ' + shown.replace('\n', '\n; ') + '\n' + text + '\n(check-sat)\n')
    return kind, len(trials), answers, wrong


def jobs_of(options, exe):
    number = 0
    while True:
        for kind in options.mode or KINDS:
            yield exe, kind, '%d.%d' % (options.seed, number), options.batch, options.z3_ms, options.out
        number += 1


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='a working compiler, to build the small program')
    parser.add_argument('--source', default=os.path.join(common.REPO, 'compiler/src'), help='the sources to test')
    parser.add_argument('--seconds', type=float, default=40, help='begin no batch after this time')
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--mode', action='append', choices=list(KINDS), help='only this kind (may be repeated)')
    parser.add_argument('--batch', type=int, default=250, help='terms in a batch')
    parser.add_argument('--z3-ms', type=int, default=2000, help='time for one question, in milliseconds')
    parser.add_argument('--most', type=int, default=5, help='show this many wrong terms and stop')
    parser.add_argument('--out', help='save wrong questions here and undecided ones under open/')
    parser.add_argument('-j', '--jobs', type=int, default=os.cpu_count())
    options = parser.parse_args()
    common.z3()
    exe = build_harness(os.path.abspath(options.silk), os.path.abspath(options.source))
    start, terms, answers, wrong = time.time(), collections.Counter(), collections.Counter(), 0
    with ProcessPoolExecutor(options.jobs) as pool:
        jobs, running = jobs_of(options, exe), collections.deque()
        while wrong < options.most:
            while len(running) < options.jobs and time.time() - start < options.seconds:
                running.append(pool.submit(batch, next(jobs)))
            if not running:
                break
            kind, count, found, bad = running.popleft().result()
            terms[kind] += count
            answers.update(found)
            for shown, values, text in bad:
                wrong += 1
                if wrong > options.most:
                    continue
                print('WRONG after %.1f s, kind %s:\n  %s\n  %s' % (
                    time.time() - start, kind, shown, values), flush=True)
                if options.out and text:
                    os.makedirs(options.out, exist_ok=True)
                    with open(os.path.join(options.out, 'rule%d.smt2' % wrong), 'w') as f:
                        f.write('; %s\n; %s\n%s\n(check-sat)\n(get-model)\n' % (
                            shown.replace('\n', '\n; '), values, text))
    kinds = ', '.join('%s %d' % pair for pair in terms.items())
    print('check_rules, seed %d, %.0f s: %d terms (%s), %d changed by rewriting: %d right, %d open in Z3, %d wrong' % (
        options.seed, time.time() - start, sum(terms.values()), kinds, sum(answers.values()), answers['unsat'],
        answers['unknown'], wrong))
    return 1 if wrong else 0


if __name__ == '__main__':
    sys.exit(main())
