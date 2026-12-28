"""Random functions that call about 30 helpers in many ways. Part of `fuzz_programs.py`.

The helpers swap through references, return references and slices, take closures and function pointers, go through
`dyn`, run effects, have a `drop`, change globals and recurse. Each has no contract, `ensures { true }`, or one that
says something true. A run gives the result of each function for one input. A right and a wrong contract about that
result follow, so the truth of both is known.
"""
import re

from fuzz_parts import Claim, Function, PRINT, indented

NUMBERS = [0, 1, 2, 3, 5, 7, 9, 12, 255, 256, 65535, 2147483648, 4294967295]
TYPES = '''var g1: u32 = 0
var g2: [4]u32 = {}
struct S { a: u32, b: u32, v: [4]u32 }
struct R<'a> { to: &'a mut u32, n: u32 }
struct G<'a> { to: &'a mut u32, k: u32 }
struct Q { q: u32 }
struct W<'a> { p: &'a mut u32 }
enum Ev { N, V(u32), P(u32, u32) }
impl Op for Q {
  fn go(self: &mut Self, x: u32) -> u32 {
    self.q += x
    return self.q
  }
}
fn seen(e: &Ev) -> u32 { return match e { .N => 0u32, .V(v) => *v, .P(a, b) => *a ^ *b } }
'''
# $true$ becomes no contract or `ensures { true }`, $true: f; g$ sometimes also one of the true facts f and g, and
# $<x, y>$ a random expression over the names in it.
HELPERS = '''interface Op { fn go(self: &mut Self, x: u32) -> u32$true$ }
impl<'a> Drop for G<'a> { fn drop(self: &mut Self) { *self.to = $<*self.to, self.k>$ } }
impl Op for S {
  fn go(self: &mut Self, x: u32) -> u32 {
    self.b = $<self.a, x, self.b>$
    self.v[x & 3] += self.a
    return $<self.b, x>$
  }
}
impl<'a> Op for W<'a> {
  fn go(self: &mut Self, x: u32) -> u32 {
    *self.p = $<*self.p, x>$
    return x
  }
}
fn hset(p: &mut u32, x: u32)$true$ { *p = $<*p, x>$ }
fn hswap(a: &mut u32, b: &mut u32)$true: *a == old(*b); *a == old(*b) && *b == old(*a)$ {
  const t = *a
  *a = *b
  *b = t
}
fn harr(v: &mut [u32], i: u32)$true: v.len == 0 || v[0] == v[0]$ {
  if (v.len != 0) { v[@cast<usize>(i) % v.len] = $<i, v[0]>$ }
}
fn hs(s: &mut S, x: u32)$true$ {
  s.a = $<s.b, x, s.v[1]>$
  s.v[x & 3] = $<s.a, x>$
}
fn hpart(s: &mut S, x: u32) -> &mut u32$true$ { return (x & 1) == 0 ? &mut s.b : &mut s.v[x & 3] }
fn hsum(s: &S) -> u32$true$ { return $<s.a, s.b, s.v[2], s.v[0]>$ }
fn hbig(s: S, x: u32) -> S$true: result.a == s.a$ {
  s.b = $<s.b, x, s.a>$
  s.v[3] = s.b
  return s
}
fn hopt(x: u32) -> Option<u32>$option$ { return (x & 1) == 0 ? .Some(x | 1) : .None }
fn hev(e: &mut Ev, x: u32)$true$ {
  match e {
    .N => { *e = Ev.V(x) },
    .V(v) => { *v = $<*v, x>$ },
    .P(a, b) => {
      *b = *a
      *a = x
    }
  }
}
fn hget(e: &Ev) -> u32$true$ { return match e { .N => 0u32, .V(v) => *v, .P(a, b) => *a ^ *b } }
fn hr(r: &mut R, x: u32)$true$ {
  *r.to = $<*r.to, r.n, x>$
  r.n = x
}
fn hmk<'a>(p: &'a mut u32, x: u32) -> R<'a>$true: result.n == x$ {
  *p = $<*p, x>$
  return R { .to = p, .n = x }
}
fn hpick<'a>(a: &'a mut u32, b: &'a mut u32, x: u32) -> &'a mut u32$true$ { return (x & 1) == 0 ? a : b }
fn hsl(v: &mut [u32], n: u32) -> &mut [u32]$true: result.len <= v.len$ {
  const m = @cast<usize>(n & 3)
  return m < v.len ? v[m..] : v[0..0]
}
fn hcb(f: mut fn(u32), x: u32)$true$ {
  f(x)
  f($<x>$)
}
fn hcbr(f: fn(u32) -> u32, x: u32) -> u32$true$ { return f(x) ^ f($<x>$) }
fn hfp(f: *fn(u32) -> u32, x: u32) -> u32$true$ { return f(x) }
fn f1(x: u32) -> u32$true$ { return $<x>$ }
fn f2(x: u32) -> u32$true$ {
  unsafe { g1 = $<x, g1>$ }
  return x + 1
}
fn hdyn(d: &mut dyn Op, x: u32) -> u32$true$ { return d.go(x) }
fn hgen<T>(x: T, y: T, b: bool) -> T$true$ { return b ? x : y }
effect fn eadd(p: &mut u32, x: u32) -> u32$true: *p == *p$ {
  *p = $<*p, x>$
  return *p
}
effect fn efail(p: &mut u32, x: u32) -> u32 ! u8$true$ {
  *p = x
  if ((x & 1) == 0) { fail 3u8 }
  *p = 7
  return x
}
fn hguard<'a>(p: &'a mut u32, x: u32) -> G<'a>$true$ {
  *p = x
  return G { .to = p, .k = x }
}
fn heat(g: G)$true$ { *g.to ^= 5 }
fn hglob(x: u32) -> u32$true$ {
  unsafe {
    g2[x & 3] = $<x, g1>$
    return g2[(x + 1) & 3]
  }
}
fn hrec(n: u32, p: &mut u32) -> u32$true: n != 0 || result == 0; n > 8 || result <= n$ {
  if (n == 0 || n > 8) { return 0 }
  *p += n
  return hrec(n - 1, p) + (*p & 1)
}
fn hfind(v: &[u32], w: u32) -> usize ensures { result <= v.len } {
  var i = 0usize
  while (i < v.len && v[i] != w) invariant { i <= v.len } decreases { v.len - i } { i += 1 }
  return i
}
'''
# One use of a helper each. $A and $B are two places that share nothing, $P is any place, $C and $D are random numbers
# that are computed before, and # is a number that makes names unique.
USES = '''hset(&mut $P, $C)
hswap(&mut $A, &mut $B)
harr(a[..], $C)
harr(a[1..4], $C)
harr(s.v[..], $C)
harr(a[@cast<usize>(k & 3)..], $C)
hs(&mut s, $C)
*hpart(&mut s, $C) = $C
x ^= hsum(&s)
s = hbig(s, $C)
if let .Some(v#) = hopt($C) { y += v# }
hev(&mut ev, $C)
z += hget(&ev)
ev = Ev.P($C, y)
var r# = R { .to = &mut $A, .n = $D }; hr(&mut r#, $D); hr(&mut r#, 3); $B += r#.n
var r# = hmk(&mut $A, $C); hr(&mut r#, 4); *r#.to += 1
const p# = hpick(&mut $A, &mut $B, k); *p# += 1; hset(p#, 2)
const q# = hsl(a[..], $C); harr(q#, 1); if (q#.len > 1) { q#[1] = 6 }
hcb(|m| { $A += m; $B ^= $A }, k + 1)
z ^= hcbr(|m| m * y + s.a, $C)
y += hfp(f1, $C)
y += hfp(f2, $C)
y += hfp(k == 1 ? f1 : f2, $C)
x += hdyn(&mut s, $C)
var q# = Q { .q = y }; x += hdyn(&mut q#, k); y = q#.q
var w# = W { .p = &mut $A }; $B += hdyn(&mut w#, k + 2)
s = hgen<S>(s, S { .a = 1, .b = x, .v = { y, 2, 3, 4 } }, $C < 9)
x = hgen<u32>(y, z, k == 1)
_ = run eadd(&mut $A, $C)
const t# = eadd(&mut $A, $C); $B = run t#
y ^= run efail(&mut x, $D) |> Effect.catch<u8>(|e#| @cast<u32>(e#) + 40)
y ^= run efail(&mut s.a, $D) |> Effect.catch<u8>(|e#| @cast<u32>(e#) + 40)
var g# = hguard(&mut $A, $D); g#.k += 1
heat(hguard(&mut $P, $C))
heat(G { .to = &mut $P, .k = 3 })
x ^= hglob($C)
unsafe { g1 = $C }
z += unsafe { g1 + g2[1] }
z += hrec(k + 1, &mut x)
z += hrec(k + 1, &mut s.b)
x += @cast<u32>(hfind(a[..], y))
$P = $C'''.split('\n')
START = '''  unsafe {
    g1 = 4
    g2 = { 1, 2, 3, 4 }
  }
  var x = 11u32
  var y = 22u32
  var z = k * 3
  var s = S { .a = 5, .b = k, .v = { 1, 2, 3, 4 } }
  var a: [6]u32 = { 9, 8, 7, 6, 5, 4 }
  var ev = Ev.N
'''
END = '''  return x ^ y * 3 ^ z * 5 ^ s.a * 7 ^ s.b * 11 ^ s.v[0] * 13 ^ s.v[1] * 17 ^ s.v[2] * 19 ^ s.v[3] * 23 ^
    a[0] * 29 ^ a[1] * 31 ^ a[2] * 37 ^ a[3] * 41 ^ a[4] * 43 ^ a[5] * 47 ^ seen(&ev) * 53 ^
    unsafe { g1 * 59 ^ g2[0] * 61 ^ g2[1] * 67 ^ g2[2] * 71 ^ g2[3] * 73 }
'''
PAIRS = [('x', 'y'), ('y', 'z'), ('s.a', 's.b'), ('s.a', 'x'), ('a[1]', 'z'), ('s.v[2]', 's.b'), ('x', 's.v[k & 3]')]
PLACES = ['x', 'y', 'z', 's.a', 's.b', 'a[2]', 'a[k & 3]', 's.v[1]', 's.v[k & 3]']
READABLE = ['x', 'y', 'z', 'k', 's.a', 's.b', 'a[1]', 'a[4]']


class Source:
    """The random parts of one program."""

    def __init__(self, rng):
        self.rng, self.count = rng, 0
        self.plain = rng.choice([.35, .7, .95, 1])  # how many helpers have no contract

    def value(self, names, depth=2):
        rng = self.rng
        if depth == 0 or rng.random() < .3:
            return rng.choice(names + ['%du32' % rng.choice(NUMBERS)])
        operator = rng.choice(['+', '-', '*', '^', '&', '|', '%', '/', '>>', '?'])
        x, y = self.value(names, depth - 1), self.value(names, depth - 1)
        if operator in '%/':
            return '(%s %s ((%s & 7) + 1))' % (x, operator, y)
        if operator == '>>':
            return '(%s >> (%s & 7))' % (x, y)
        if operator == '?':
            return '(%s < %s ? %s : %s)' % (x, y, self.value(names, depth - 1), self.value(names, depth - 1))
        return '(%s %s %s)' % (x, operator, y)

    def contract(self, at):
        kind = self.rng.random()
        if kind < self.plain:
            return ''
        if at.group(1) == 'option':
            return self.rng.choice([' ensures { true }', ' ensures .Some(v) { v >= x }'])
        if not at.group(2) or kind < self.plain + (1 - self.plain) * .6:
            return ' ensures { true }'
        return ' ensures { %s }' % self.rng.choice(at.group(2).split('; '))

    def helpers(self):
        text = re.sub(r'\$(true|option)(?:: (.*?))?\$', self.contract, HELPERS)
        return re.sub(r'\$<(.*?)>\$', lambda at: self.value(at.group(1).split(', ')), text)

    def use(self):
        """A use of a helper, in a block of its own."""
        rng = self.rng
        self.count += 1
        text = rng.choice(USES + ['$P = ' + self.value(READABLE)]).replace('#', str(self.count))
        a, b = rng.sample(rng.choice(PAIRS), 2)
        for name, place in [('$A', a), ('$B', b), ('$P', rng.choice(PLACES))]:
            text = text.replace(name, place)
        numbers = []
        for name, depth in [('$C', 1), ('$D', 0)]:
            if name in text:
                numbers.append('const c%s = %s' % (name[1], self.value(READABLE, depth)))
                text = text.replace(name, 'c' + name[1])
        return ['{'] + ['  ' + line for line in numbers + text.split('; ')] + ['}']

    def statement(self, depth=1):
        kind = self.rng.random() if depth > 0 else 0
        if kind < .92:
            return self.use()
        inner = indented(self.statement(depth - 1))
        if kind < .95:
            test = '%s > %s' % (self.value(READABLE, 1), self.value(READABLE, 1))
            return ['if (%s) {' % test] + inner + ['} else {'] + indented(self.statement(depth - 1)) + ['}']
        self.count += 1
        i, end, clauses = 'turn%d' % self.count, '3', ''
        if kind < .975:
            end = 'k + 2'
            clauses = ' invariant { %s <= k + 2 } decreases { k + 2 - %s }' % (i, i)
        return ['for (var {0} = 0u32; {0} < {1}; {0}++){2} {{'.format(i, end, clauses)] + inner + ['}']


class Calls:
    name = 'calls'

    def functions(self, rng):
        source = Source(rng)
        self.prelude = PRINT + TYPES + source.helpers()
        out = []
        for number in range(8):
            lines = [line for _ in range(rng.randrange(2, 8)) for line in source.statement()]
            body = START + ''.join('  %s\n' % line for line in lines) + END
            out.append(Function(number, 'fn t%d(k: u32) -> u32 {\n%s}\n' % (number, body), (rng.randrange(3), body)))
        return out

    def probe(self, functions):
        """Prints the result of each function for its input."""
        calls = ''.join('  put(%d)\n  put(t%d(%d))\n  newLine()\n' % (f.number, f.number, f.data[0]) for f in functions)
        return self.prelude + ''.join(f.source for f in functions) + 'fn main() -> i32 {\n%s  return 0\n}\n' % calls

    def claims(self, rng, functions, rows):
        out = []
        for f in functions:
            (k, body), result = f.data, rows[f.number][0]
            for name, requires, ensures in [
                    ('bad%d', rng.choice(['k == %d' % k, 'k < 3']), 'k != %d || result != %d' % (k, result)),
                    ('good%d', 'k == %d' % k, 'result == %d' % result)]:
                name %= f.number
                source = 'fn %s(k: u32) -> u32\n  requires { %s }\n  ensures { %s }\n{\n%s}\n' % (
                    name, requires, ensures, body)
                out.append(Claim(name, source, f, ensures, requires, isExact=True))
        return out

    def trial(self, claim):
        return '  const k = %du32\n  const result = %s(k)\n  return (%s) ? 0u32 : 1u32\n' % (
            claim.function.data[0], claim.name, claim.ensures)

    def inputs(self, claim, values):
        return ['const k = %su32' % values.get('k', 0), 'const result = %s(k)' % claim.name]
