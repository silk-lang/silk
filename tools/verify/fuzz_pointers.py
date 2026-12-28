"""Random `unsafe` functions with raw pointers that are always valid. Part of `fuzz_programs.py`.

Every function has a few locals, arrays and structs, and pointers to them and to parts of the parameter `s`: in locals,
in an array, in structs, in an enum and behind a pointer to a pointer. Two more pointers, `u` and `w`, come from outside
and may be the same. The function moves the pointers around, writes through them (also single bytes) and copies some of
what it has into `s.m` at the end, where a contract can speak about it.
"""
from fuzz_memory import Memory, RANDOM
from fuzz_parts import PRINT, Statements, literal

HELPERS = '''struct S { c: u32, d: [4]u32, m: [4]u32, h: u8 }
struct Q { u: u32, w: u8, p: *u32, v: [2]*u32 }
enum E { N, P(*u32), K(u32), R { a: u8, p: *u32 } }
fn either(p: *u32, q: *u32, c: bool) -> *u32 { return c ? p : q }
fn putPointer(at: **u32, p: *u32) { unsafe { *at = p } }
fn put32(p: *u32, v: u32) { unsafe { *p = v } }
fn get32(p: *const u32) -> u32 { return unsafe { *p } }
fn increase(x: &mut u32) ensures { *x == old(*x) + 1 } { *x += 1 }
fn zero(v: &mut [u32]) ensures { true } {
  for (var j = 0usize; j < v.len; j++) invariant { j <= v.len } decreases { v.len - j } { v[j] = 0 }
}
fn swapPointers(x: **u32, y: **u32) { unsafe {
  const t = *x
  *x = *y
  *y = t
} }
fn through(e: &E, v: u32) {
  match e { .N => {}, .P(p) => unsafe { **p = v }, .K(_) => {}, .R { a, p } => unsafe { **p = v } }
}
'''
STATE = '''fn state(q: &mut u64) -> S {
  return S { .c = some(q), .d = { some(q), some(q), some(q), some(q) }, .m = { 0, 0, 0, 0 }, .h = 1 }
}
'''


def facts():
    out = []
    for place in ['s.m[0]', 's.m[1]', 's.m[2]', 's.m[3]', 'result']:
        for number in (0, 1, 2, 3, 4, 5, 7, 9):
            out += ['%s == %d' % (place, number), '%s != %d' % (place, number)]
        out += ['%s == %s' % (place, other) for other in ('i', 'n', 'k', 'O(s.c)', 's.c', 'O(s.d[0])')]
        out += [case + place + test for case, test in [
            ('n != 0 || ', ' == 0'), ('n != 0 || ', ' == i'), ('i > 1 || ', ' == 9'), ('i != 0 || ', ' == 1')]]
    for place in ['s.c', 's.d[0]', 's.d[1]', 's.d[2]', 's.d[3]']:
        same = '%s == O(%s)' % (place, place)
        out += [same, place + ' == 0', place + ' != 7', 'n != 0 || ' + same, 'n == 1 || ' + same, 'i != 2 || ' + same]
    return out + ['s.m[0] == s.m[1]', 's.m[0] != s.m[1]', 's.m[1] == s.m[2]', 'result == s.m[0]', 's.m[2] != s.m[3]']


class Body(Statements):
    def __init__(self, rng):
        self.locals, self.pointers = [], ['p', 'q', 'u', 'w']
        super().__init__(rng, self.locals, self.pointers)

    def index(self, count):
        if self.rng.random() < .4:
            return str(self.rng.randrange(count))
        value = self.rng.choice(['i', 'n', 'k', 'x', 'i + n'] + self.locals)
        return '@cast<usize>((%s) %% %d)' % (value, count)

    def pointer(self, depth=2):
        """A `*u32` that is valid."""
        rng = self.rng
        kind = rng.random()
        if kind < .32 or depth <= 0:
            return rng.choice(['p', 'q', 'u', 'w'] + ['@cast<*u32>(&mut %s)' % x for x in 'xxyz'] +
                              ['@cast<*u32>(&mut s.c)', '@cast<*u32>(&mut st.u)'])
        if kind < .44:
            return '@cast<*u32>(&mut %s[%s])' % (rng.choice(['a', 'b', 's.d']), self.index(4))
        if kind < .58:
            return rng.choice(self.pointers)
        if kind < .68:
            return 'ps[%s]' % self.index(3)
        if kind < .75:
            return rng.choice(['st.p', 'st.v[%s]' % self.index(2), 'su.p'])
        if kind < .80:
            return '(*pp)'
        if kind < .92:
            return '(%s ? %s : %s)' % (self.condition(), self.pointer(0), self.pointer(0))
        if kind < .96:
            return '(@cast<*u32>(&mut a[0]) + %s)' % self.index(4)
        return 'either(%s, %s, %s)' % (self.pointer(0), self.pointer(0), self.condition())

    def place_of_pointer(self):
        """A `**u32` that is valid."""
        places = ['p', 'q', 'ps[%s]' % self.index(3), 'st.p', 'st.v[%s]' % self.index(2), 'su.p']
        return self.rng.choice(['pp'] + ['@cast<**u32>(&mut %s)' % place for place in places])

    def value(self, depth=1):
        """A `u32`."""
        rng = self.rng
        kind = rng.random()
        if kind < .25:
            return rng.choice(['0u32', '1u32', '2u32', '3u32', '7u32', '200u32'])
        if kind < .55:
            return rng.choice(['i', 'n', 'k', 'x', 'y', 'z'] + self.locals)
        if kind < .7:
            return '*' + self.pointer(1)
        if kind < .78:
            place = 'a[%s]' % self.index(4), 's.d[%s]' % self.index(4)
            return rng.choice(['s.c', *place, 'get32(%s)' % self.pointer(0)])
        if depth <= 0:
            return rng.choice(['i', 'n', '1u32'])
        return '(%s %s %s)' % (self.value(depth - 1), rng.choice('++-^&'), self.value(depth - 1))

    def condition(self):
        choice = self.rng.choice
        left = choice(['i', 'n', 'k', 'x', 'y'] + self.locals)
        return '%s %s %s' % (left, choice(['==', '!=', '<', '>']), choice(['0u32', '1u32', '2u32', '3u32', 'n', 'i']))

    def simple(self):
        choice, value, index, pointer = self.rng.choice, self.value, self.index, self.pointer
        numbers = lambda: choice(['x', 'y', 'z', 's.c', 'st.u'] + ['%s[%s]' % (a, index(4)) for a in ('a', 's.d', 'b')])
        pointers = lambda: choice(['p', 'q', 'ps[%s]' % index(3), 'st.p', 'st.v[%s]' % index(2), '*pp'])
        return [
            (18, lambda: ['*%s %s %s' % (pointer(), choice(['=', '=', '+=']), value())]),
            (6, lambda: ['%s = %s' % (numbers(), value())]),
            (12, lambda: ['%s = %s' % (pointers(), pointer())]),
            (4, lambda: ['pp = ' + self.place_of_pointer()]),
            (4, lambda: ['*%s = %s' % (self.place_of_pointer(), pointer())]),
            (2, lambda: [choice(['su = st', 'st = su', 'a = b', 'b = a', 'a = s.d', 's.d = b'])]),
            (3, lambda: ['e = ' + choice(['.N', '.P(%s)' % pointer(0), '.K(%s)' % value(),
                                          '.R { .a = 1, .p = %s }' % pointer(0)])]),
            (3, lambda: [choice(['through(&e, %s)' % value(), 'if let .P(h) = &e { **h = %s }' % value()])]),
            (8, lambda: [self.call()]),
            (3, lambda: ['*(@cast<*u8>(%s) + %d) = @cast<u8>(%s)' % (pointer(1), self.rng.randrange(4), value())]),
            (3, lambda: [self.declare('const', 'v', 'u32', value(), self.locals)]),
            (4, lambda: [self.declare('var', 'p', '*u32', pointer(), self.pointers)]),
            (2, lambda: ['if (%s) { return %s }' % (self.condition(), value())]),
        ]

    def declare(self, how, prefix, type, first, names):
        names.append(self.name(prefix))
        return '%s %s: %s = %s' % (how, names[-1], type, first)

    def call(self):
        pointer, places = self.pointer, self.place_of_pointer
        return self.rng.choice([
            'put32(%s, %s)' % (pointer(), self.value()), 'putPointer(%s, %s)' % (places(), pointer(0)),
            'swapPointers(%s, %s)' % (places(), places()), 'increase(&mut *%s)' % pointer(0),
            'increase(&mut a[%s])' % self.index(4), 'zero(a[..])', 'zero(b[1..3])', 'zero(s.d[%s..])' % self.index(4)])

    def function(self, length):
        choice = self.rng.choice
        # What `u` and `w` lead to is written first, as a counterexample does not say what was there.
        lines = ['*u = ' + choice(['1', 'i', '4']), '*w = ' + choice(['2', 'n', '9'])]
        lines += ['var x = ' + choice(['0u32', 'i', '5u32']), 'var y = ' + choice(['1u32', 'n', '6u32']),
                 'var z = 9u32', 'var a: [4]u32 = { 1, 2, 3, 4 }', 'var b: [4]u32 = { i, 0, 0, 7 }',
                 'var p: *u32 = &mut x', 'var q: *u32 = &mut y',
                 'var ps: [3]*u32 = { &mut x, &mut y, &mut %s }' % choice(['z', 'a[1]', 's.c']),
                 'var st = Q { .u = 4, .w = 1, .p = &mut y, .v = { &mut z, &mut b[2] } }', 'var su = st',
                 'var pp: **u32 = &mut p', 'var e: E = .P(&mut z)']
        lines += [line for _ in range(length) for line in self.statement(2)]
        for k in range(4):
            seen = ['x', 'y', 'z', 'a[%s]' % self.index(4), 'b[%s]' % self.index(4), '*p', '*q', '*u', '*w', 'st.u',
                    '*st.p', '*ps[%s]' % self.index(3)]
            lines.append('s.m[%d] = %s' % (k, choice(seen)))
        return ['unsafe {'] + ['  ' + line for line in lines + ['return ' + self.value()]] + ['}']


class Pointers(Memory):
    name = 'pointers'
    prelude = PRINT + HELPERS + RANDOM + STATE
    signature = 's: &mut S, u: *u32, w: *u32, i: u32, n: u32, k: u32'
    body = Body
    lengths = (4, 10), (20, 45)
    facts = facts()
    checkSignature = 's: &S, s0: &S, i: u32, n: u32, k: u32, result: u32'
    checkArguments = '&s, &s0, i, n, k, result'
    setup = '''    var s = state(&mut q)
    const s0 = s
    var outside: [2]u32 = {}
    const u: *u32 = &mut outside[0]
    const w: *u32 = &mut outside[@cast<usize>(some(&mut q) & 1)]
    const i = some(&mut q)
    const n = some(&mut q)
    const k = some(&mut q)
'''
    call = '(&mut s, u, w, i, n, k)'

    def inputs(self, claim, values):
        get = lambda name, type='u32': literal(int(values.get(name, 0)), type)
        d, m = (', '.join(get('s.%s[%d]' % (part, k)) for k in range(4)) for part in 'dm')
        # The two pointers may overlap by some bytes. If they are further apart, the distance does not matter.
        distance = int(values.get('w', 0)) - int(values.get('u', 0))
        lines = ['var s = S { .c = %s, .d = { %s }, .m = { %s }, .h = %s }' % (get('s.c'), d, m, get('s.h', 'u8')),
                 'const s0 = s',
                 'var outside: [16]u8 = {}',
                 'const u = @cast<*u32>(&mut outside[4])',
                 'const w = @cast<*u32>(&mut outside[%d])' % (4 + distance if abs(distance) < 4 else 12)]
        lines += ['const %s = %s' % (name, get(name)) for name in 'ink']
        return lines + ['const result = %s%s' % (claim.name, self.call)]
