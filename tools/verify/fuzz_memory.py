"""Random functions that write to structs, arrays, enums and slices behind references. Part of `fuzz_programs.py`.

They call helpers with and without contracts, choose references, put them into structs and closures, copy structs and
put parts of them back, and loop with clauses that say nothing about what the loop writes. The facts to state about them
come from a fixed list. 6000 runs with random inputs say which of them a function breaks, and those that break rarely
are the ones that `silk verify` gets most of.
"""
import re

from fuzz_parts import Claim, Function, PRINT, Statements, literal

HELPERS = '''struct T { x: u8, y: u32 }
enum E { N, V(u8), W { p: u16, q: u32 }, B(bool) }
struct S { a: u8, b: [4]u16, c: u32, d: [2]T, e: E }
struct H<'a> { m: &'a mut u32, v: &'a mut [u16], k: u32 }
fn tagOf(e: &E) -> u32 { return match e { .N => 0u32, .V(_) => 1u32, .W { p, q } => 2u32, .B(_) => 3u32 } }
fn valueOf(e: &E) -> u32 {
  return match e { .N => 0u32, .V(v) => @cast<u32>(*v), .W { p, q } => *q + *p, .B(b) => *b ? 1u32 : 0u32 }
}
fn setY(t: &mut T, v: u32) ensures { t.y == v } { t.y = v }
fn setYOnly(t: &mut T, v: u32) ensures { t.y == v && t.x == old(t.x) } { t.y = v }
fn setX(t: &mut T, v: u32) { t.x = @cast<u8>(v) }
fn first(w: &mut [u16], v: u32) ensures { w.len == 0 || w[0] == @cast<u16>(v) } {
  if (w.len != 0) { w[0] = @cast<u16>(v) }
}
fn firstPlain(w: &mut [u16], v: u32) { if (w.len != 0) { w[0] = @cast<u16>(v) } }
fn last(w: &mut [u16], v: u32) ensures { true } { if (w.len != 0) { w[w.len - 1] = @cast<u16>(v) } }
fn bump(x: &mut u32) -> u32 ensures { *x == old(*x) + 1 && result == old(*x) } {
  const y = *x
  *x += 1
  return y
}
fn pick<'a>(x: &'a mut u32, y: &'a mut u32, c: bool) -> &'a mut u32 ensures { true } { return c ? x : y }
fn pickPlain<'a>(x: &'a mut u32, y: &'a mut u32, c: bool) -> &'a mut u32 { return c ? x : y }
fn half(x: u32) -> Option<u32> { return x % 2 == 0 ? .Some(x / 2) : .None }
fn fillE(e: &mut E, v: u32) { if let .W { p, q } = e { *q = v } }
'''
RANDOM = '''fn next(q: &mut u64) -> u32 {
  *q ^= *q << 13
  *q ^= *q >> 7
  *q ^= *q << 17
  return @cast<u32>(*q >> 20)
}
fn some(q: &mut u64) -> u32 {
  const k = next(q)
  return k & 7 == 0 ? next(q) : (k >> 4) & 3
}
'''
STATE = '''fn state(q: &mut u64) -> S {
  const k = some(q) & 3
  const e: E = k == 0 ? .N : k == 1 ? .V(@cast<u8>(some(q))) :
    k == 2 ? .W { .p = @cast<u16>(some(q)), .q = some(q) } : .B(some(q) & 1 == 1)
  return S {
    .a = @cast<u8>(some(q)),
    .b = { @cast<u16>(some(q)), @cast<u16>(some(q)), @cast<u16>(some(q)), @cast<u16>(some(q)) },
    .c = some(q),
    .d = { T { .x = @cast<u8>(some(q)), .y = some(q) }, T { .x = @cast<u8>(some(q)), .y = some(q) } },
    .e = e
  }
}
'''
PLACES = ['s.a', 's.b[0]', 's.b[1]', 's.b[2]', 's.b[3]', 's.c', 's.d[0].x', 's.d[0].y', 's.d[1].x', 's.d[1].y',
          'tagOf(&s.e)', 'valueOf(&s.e)', '*r']


def facts():
    """Conditions about the state after a call. `O(place)` stands for the old value of a place."""
    out = []
    for place in PLACES + ['t[%d]' % k for k in range(4)]:
        if_there = 't.len <= %s || ' % place[2] if place[0] == 't' and place[1] == '[' else ''
        tests = ['== O(%s)' % place, '== 0', '== 1', '== 3', '== 7', '!= 1', '>= O(%s)' % place, '!= O(%s)' % place]
        out += ['%s%s %s' % (if_there, place, test) for test in tests]
    for place in PLACES:
        same = '%s == O(%s)' % (place, place)
        cases = ['n != 0', 'i != 2', 'n == 2', 'O(s.c) == 1', 'O(tagOf(&s.e)) == 2']
        out += ['%s || %s' % (case, same) for case in cases]
        out += ['result == O(%s)' % place, 'result == ' + place]
    return out + ['result == 0', 'result != 7', 'result == i', 'result == n', 's.c == *r', 's.c != *r',
                  's.d[0].y == O(s.d[1].y)', 's.d[1].y == O(s.d[0].y)', 's.d[0].y != s.d[1].y', 's.c <= O(s.c)',
                  's.c - O(s.c) <= 1', 's.c - O(s.c) <= 7', '*r - O(*r) <= 7']


def old_values(fact):
    """`fact` for a run, where s0, t0 and r0 hold what s, t and *r were before the call."""
    def renamed(at):
        return re.sub(r'\bs\.', 's0.', at.group(1)).replace('*r', 'r0').replace('t[', 't0[')
    return re.sub(r'O\(((?:[^()]|\([^()]*\))*)\)', renamed, fact)


class Body(Statements):
    """Statements over the parameters s, t, r, i and n of `Memory.signature`."""

    def __init__(self, rng):
        self.locals, self.arrays = [], []
        super().__init__(rng, self.locals, self.arrays)

    def index(self, count):
        rng = self.rng
        return str(rng.randrange(count)) if rng.random() < .4 else '@cast<usize>(%s & %d)' % (self.value(0), count - 1)

    def value(self, depth=1):
        """A `u32`."""
        rng = self.rng
        kind = rng.random()
        if kind < .25:
            return rng.choice(['0u32', '1u32', '2u32', '3u32', '7u32', '200u32'])
        if kind < .5:
            return rng.choice(['i', 'n'] + self.locals)
        if kind < .62:
            return rng.choice(['s.c', '*r', '@cast<u32>(s.a)', 'valueOf(&s.e)'])
        if kind < .75 and self.arrays and rng.random() < .4:
            return '%s[%s]' % (rng.choice(self.arrays), self.index(4))
        if depth <= 0:
            return rng.choice(['i', 'n', '1u32'])
        if kind < .75:
            return rng.choice(['@cast<u32>(s.b[%s])' % self.index(4), 's.d[%s].y' % self.index(2)])
        return '(%s %s %s)' % (self.value(depth - 1), rng.choice('++-^&'), self.value(depth - 1))

    def condition(self):
        if self.rng.random() < .1:
            return 'tagOf(&s.e) == %du32' % self.rng.randrange(4)
        return '%s %s %s' % (self.value(), self.rng.choice(['==', '!=', '<', '>', '<=']), self.value(0))

    def simple(self):
        choice, value, index = self.rng.choice, self.value, self.index
        table = [
            (5, lambda: ['s.a = @cast<u8>(%s)' % value()]),
            (6, lambda: ['s.b[%s] = @cast<u16>(%s)' % (index(4), value())]),
            (4, lambda: ['s.c %s %s' % (choice(['=', '+=', '^=']), value())]),
            (5, lambda: ['s.d[%s].%s' % (index(2), choice(['x = @cast<u8>(%s)', 'y = %s']) % value())]),
            (4, lambda: ['*r %s %s' % (choice(['=', '+=']), value())]),
            (5, self.store_in_slice),
            (4, lambda: ['s.e = ' + choice(['.N', '.V(@cast<u8>(%s))' % value(), '.W { .p = 3, .q = %s }' % value(),
                                            '.B(%s)' % self.condition()])]),
            (4, self.change_payload),
            (4, self.declare),
            (3, self.declare_array),
            (11, self.call),
            (3, self.choose_reference),
            (2, self.closure),
            (3, self.struct_of_references),
            (2, self.copy_and_restore),
            (2, self.optional),
            (2, lambda: ['{', '  const z = s.d[0]', '  s.d[0] = s.d[1]', '  s.d[1] = z', '}']),
            (3, lambda: ['if (%s) { return %s }' % (self.condition(), value())]),
        ]
        variables = [name for name in self.locals if name[0] == 'v']
        if variables:
            table.append((4, lambda: ['%s %s %s' % (choice(variables), choice(['=', '+=']), value())]))
        if self.arrays:
            table.append((3, lambda: ['%s[%s] = %s' % (choice(self.arrays), index(4), value())]))
        return table

    def store_in_slice(self):
        j = self.name('j')
        return ['const %s = @cast<usize>(%s & 7)' % (j, self.value()),
                'if (%s < t.len) { t[%s] = @cast<u16>(%s) }' % (j, j, self.value())]

    def first(self, value):
        """A name for `value`, and the line that computes it. Memory that is borrowed later can still be read there."""
        name = self.name('x')
        return name, 'const %s = %s' % (name, value)

    def change_payload(self):
        x, line = self.first(self.value())
        change = self.rng.choice(['*p = 5', '*q = ' + x, '*q += *p'])
        return [line, 'match &mut s.e {', '  .V(v) => { *v = @cast<u8>(%s) },' % x, '  .W { p, q } => { %s },' % change,
                '  .B(b) => { *b = !*b },', '  .N => {},', '}']

    def declare(self):
        name, first = self.name('v'), self.value()
        self.locals.append(name)
        return ['var %s: u32 = %s' % (name, first)]

    def declare_array(self):
        name, first, third = self.name('w'), self.value(), self.value()
        self.arrays.append(name)
        return ['var %s: [4]u32 = { %s, 0, %s, 9 }' % (name, first, third)]

    def call(self):
        rng, (v, line), (c, test) = self.rng, self.first(self.value()), self.first(self.condition())
        (at, place), (part, slice) = self.first(self.index(2)), self.first(self.index(4))
        call = rng.choice([
            'setY(&mut s.d[AT], V)', 'setYOnly(&mut s.d[AT], V)', 'setX(&mut s.d[AT], V)', 'first(t, V)',
            'last(s.b[..], V)', 'first(s.b[%d..], V)' % rng.randrange(4), 'firstPlain(s.b[PART..], V)',
            'last(s.b[..PART], V)', '_ = bump(r)', '_ = bump(&mut s.c)', '_ = bump(&mut s.d[AT].y)',
            'fillE(&mut s.e, V)', '*pick(r, &mut s.c, C) = V', '*pickPlain(&mut s.d[AT].y, &mut s.c, C) = V',
            'if (t.len > 3) { last(t[1..3], V) }'])
        lines = []
        for word, name, first in [('AT', at, place), ('PART', part, slice), ('V', v, line), ('C', c, test)]:
            if re.search(r'\b%s\b' % word, call):
                call = re.sub(r'\b%s\b' % word, name, call)
                lines.append(first)
        return lines + [call]

    def choose_reference(self):
        q, (c, test) = self.name('q'), self.first(self.condition())
        other = self.rng.choice(['c', 'd[1].y', 'd[%s].y' % self.index(2)])
        return [test, '{', '  var %s: &mut u32 = r' % q, '  if (%s) { %s = &mut s.%s }' % (c, q, other),
                '  *%s = %s' % (q, self.rng.choice(['7', 'n', '*%s + 1' % q])), '}']

    def closure(self):
        q, place = self.name('q'), self.rng.choice(['c', 'd[0].y', 'd[1].y'])
        return ['{', '  const %s = |z: u32| { s.%s = z }' % (q, place),
                '  %s(%s)' % (q, self.rng.choice(['i', 'n', '8'])), '}']

    def struct_of_references(self):
        q, choice = self.name('q'), self.rng.choice
        number, slice = choice(['r', '&mut s.c']), choice(['t', 's.b[..]', 's.b[1..]'])
        use = choice(['*Q.m = i', 'if (Q.v.len > 1) { Q.v[1] = 3 }', '_ = bump(Q.m)', 'Q.k += 1', 'first(Q.v, 4)'])
        return ['{', '  var %s = H { .m = %s, .v = %s, .k = 0 }' % (q, number, slice), '  ' + use.replace('Q', q), '}']

    def copy_and_restore(self):
        q, part = self.name('q'), self.rng.choice(['b', 'c', 'd', 'e'])
        lines = ['const %s = *s' % q] + [line for _ in range(self.rng.randrange(1, 3)) for line in self.statement(0)]
        return lines + ['*s = %s' % q if self.rng.random() < .6 else 's.{0} = {1}.{0}'.format(part, q)]

    def optional(self):
        h = self.name('h')
        return ['if let .Some(%s) = half(%s) { s.c = %s }' % (h, self.value(), h)]

    def function(self, length):
        lines = [line for _ in range(length) for line in self.statement(2)]
        return lines + ['return ' + self.value()]


class Memory:
    name = 'memory'
    prelude = PRINT + HELPERS + RANDOM + STATE
    signature = 's: &mut S, t: &mut [u16], r: &mut u32, i: u32, n: u32'
    body = Body
    lengths = (2, 6), (15, 35)  # the number of statements in most batches, and in those with long functions
    facts = facts()
    checkSignature = 's: &S, s0: &S, t: &[u16], t0: &[u16], r: &u32, r0: u32, i: u32, n: u32, result: u32'
    checkArguments = '&s, &s0, t, t0, r, r0, i, n, result'
    setup = '''    var s = state(&mut q)
    const s0 = s
    var cells: [6]u16 = { @cast<u16>(some(&mut q)), @cast<u16>(some(&mut q)), @cast<u16>(some(&mut q)), 0, 1, 2 }
    cells[3] = @cast<u16>(some(&mut q))
    const before = cells
    const len = @cast<usize>(next(&mut q) % 7)
    const t: &mut [u16] = cells[..len]
    const t0: &[u16] = before[..len]
    var cell = some(&mut q)
    const r0 = cell
    const r = &mut cell
    const i = some(&mut q)
    const n = some(&mut q)
'''
    call = '(&mut s, t, r, i, n)'

    def functions(self, rng):
        isLong = rng.random() < .25
        length = self.lengths[isLong]
        out = []
        for number in range(6 if isLong else 18):
            lines = self.body(rng).function(rng.randrange(*length))
            text = ' {\n%s}\n' % ''.join('  %s\n' % line for line in lines)
            out.append(Function(number, 'fn q%d(%s) -> u32%s' % (number, self.signature, text), text))
        return out

    def runs(self, name, check):
        """Statements that call `name` with 6000 random inputs and do `check` after each call."""
        return '''  var q = 88172645463325252u64
  for (var run = 0u32; run < 6000; run++) {
%s    const result = %s%s
    %s
  }
''' % (self.setup, name, self.call, check)

    def probe(self, functions):
        """Prints how often each function breaks each fact of the list."""
        count = len(self.facts)
        text = self.prelude + 'fn check(%s, bad: &mut [%d]u32) {\n' % (self.checkSignature, count)
        text += ''.join('  if (!(%s)) { bad[%d]++ }\n' % (old_values(f), k) for k, f in enumerate(self.facts)) + '}\n'
        for f in functions:
            runs = self.runs('q%d' % f.number, 'check(%s, &mut bad)' % self.checkArguments)
            text += '''%sfn m%d() {
  var bad: [%d]u32 = {}
%s  put(%d)
  for (var k = 0usize; k < %d; k++) { put(bad[k]) }
  newLine()
}
''' % (f.source, f.number, count, runs, f.number, count)
        return text + 'fn main() -> i32 {\n%s  return 0\n}\n' % ''.join('  m%d()\n' % f.number for f in functions)

    def claims(self, rng, functions, rows):
        out = []
        for f in functions:
            broken = sorted((bad, k) for k, bad in enumerate(rows[f.number]) if bad)
            kept = [k for k, bad in enumerate(rows[f.number]) if not bad]
            chosen = [k for _, k in broken[:4] + rng.sample(broken, min(3, len(broken)))]
            for k in dict.fromkeys(chosen + rng.sample(kept, min(3, len(kept)))):
                name = 'c%d_%d' % (f.number, k)
                source = 'fn %s(%s) -> u32\n  ensures { %s }%s' % (
                    name, self.signature, self.facts[k].replace('O(', 'old('), '\n' + f.data[1:])
                out.append(Claim(name, source, f, old_values(self.facts[k])))
        return out

    def trial(self, claim):
        check = 'if (!(%s)) { bad++ }' % claim.ensures
        return '  var bad = 0u32\n' + self.runs(claim.name, check) + '  return bad\n'

    def inputs(self, claim, values):
        length = int(values.get('t.len', 0))
        cells = re.findall(r'\d+', values.get('t', ''))
        if length > 1000:
            return None
        # Of a long slice, only the elements that are not 0 are told, by their index.
        cells += [values.get('t[%d]' % k, '0') for k in range(len(cells), max(length, 1))]
        get = lambda name, type='u32': literal(int(values.get(name, 0)), type)
        variant = int(re.sub(r'\D', '', values.get('s.e', '')) or 0)
        e = ['.N', '.V(%s)' % get('s.e.V', 'u8'), '.W { .p = %s, .q = %s }' % (get('s.e.W.p', 'u16'), get('s.e.W.q')),
             '.B(%s)' % values.get('s.e.B', 'false')][variant]
        d = ', '.join('T { .x = %s, .y = %s }' % (get('s.d[%d].x' % k, 'u8'), get('s.d[%d].y' % k)) for k in (0, 1))
        b = ', '.join(get('s.b[%d]' % k, 'u16') for k in range(4))
        return ['var s = S { .a = %s, .b = { %s }, .c = %s, .d = { %s }, .e = %s }' % (
                    get('s.a', 'u8'), b, get('s.c'), d, e),
                'const s0 = s',
                'var cells: [%d]u16 = { %s }' % (len(cells), ', '.join(cells)),
                'const before = cells',
                'const t: &mut [u16] = cells[..%d]' % length,
                'const t0: &[u16] = before[..%d]' % length,
                'var cell = ' + get('*r'),
                'const r0 = cell',
                'const r = &mut cell',
                'const i = ' + get('i'),
                'const n = ' + get('n'),
                'const result = %s%s' % (claim.name, self.call)]
