"""Random integer functions of two parameters, 8 to 128 bits wide. Part of `fuzz_programs.py`.

Most batches limit each parameter to 256 values in a row, near 0 or near another border, with a `requires`. The runs
then go through all 65536 inputs, so the truth of a contract is known. The other batches have no `requires` and run
values of the whole width.
"""
import re

from fuzz_parts import Claim, Function, PRINT, indented, literal

TYPES = ['u32'] * 5 + ['u64'] * 4 + ['i32'] * 4 + ['i64'] * 3 + ['u8'] * 3 + ['i8'] * 2 + ['u16', 'i16', 'u128', 'i128']
WIDE = '''fn wide(k: u32, width: u32) -> u128 {
  if (k < 64) { return @cast<u128>(@cast<i128>(k) - 32) }
  if (k < 128) { return 1u128 << ((k - 64) % width) }
  if (k < 192) { return (1u128 << ((k - 128) % width)) - 1 }
  const h = @cast<u128>(k) * 0x9E3779B97F4A7C15u128 * 0xD6E8FEB86659FD93u128
  return h ^ (h >> 61)
}
'''
# Small changes that turn a function into one that differs for some inputs, or for none.
CHANGES = [(' + ', ' - '), (' - ', ' + '), (' & ', ' | '), (' | ', ' ^ '), (' ^ ', ' | '), (' < ', ' <= '),
           (' <= ', ' < '), (' > ', ' >= '), (' >= ', ' > '), (' == ', ' <= '), (' && ', ' || '), (' + ', ' | '),
           (' + ', ' ^ '), (' * ', ' + '), (' / ', ' % ')]


def width(type):
    return int(type[1:])


def unsigned(type):
    return 'u' + type[1:]


class Body:
    """The body of one function. `names` holds (expression, type) of what can be read."""

    def __init__(self, rng, names):
        self.rng, self.names, self.count = rng, names, 0

    def constant(self, type):
        rng, w = self.rng, width(type)
        near = [0, 1, 2, 3, 4, 5, 7, 8, 10, 15, 16, 31, 63, 64, 100, 127, 128, 255, 256, 1000]
        edges = [(1 << w) - 1, (1 << w) - 2, 1 << (w - 1), (1 << (w - 1)) - 1, 1 << rng.randrange(w),
                 (1 << rng.randrange(1, w + 1)) - 1, rng.getrandbits(w)]
        return literal(rng.choice(near + edges), type)

    def value(self, type, depth):
        """An expression of `type`. Every step is cast back, so it wraps, and nothing divides by zero."""
        rng, w = self.rng, width(type)
        deeper = lambda of=type: self.value(of, depth - 1)
        cast = lambda text: '@cast<%s>(%s)' % (type, text)
        if depth <= 0 or rng.random() < .12:
            if rng.random() < .75:
                name, of = rng.choice(self.names)
                return name if of == type else cast(name)
            return self.constant(type)
        kind = rng.random()
        if kind < .34:
            return cast('%s %s %s' % (deeper(), rng.choice('++--*&|^'), deeper()))
        if kind < .50:
            divisor = self.constant('u8') if rng.random() < .5 else deeper('u8')
            if rng.random() < .8 or w < 16:
                divisor = '%s & 127' % divisor
            return cast('%s %s (%s + 1)' % (deeper(), rng.choice('/%'), cast(divisor)))
        if kind < .64:
            by = str(rng.randrange(w)) if rng.random() < .6 else '(%s & %d)' % (deeper('u32'), w - 1)
            return cast('%s %s %s' % (deeper(), rng.choice(['<<', '>>']), by))
        if kind < .80:
            return cast(deeper(rng.choice(TYPES)))
        if kind < .92:
            return '(%s ? %s : %s)' % (self.condition(depth - 1), deeper(), deeper())
        if kind < .95:
            return cast(('-' if type[0] == 'i' else '~') + deeper())
        if type[0] == 'u':
            return cast('@popcount(%s)' % deeper(rng.choice(['u8', 'u32', 'u64'])))
        return self.constant(type)

    def condition(self, depth):
        rng = self.rng
        if depth > 0 and rng.random() < .2:
            return '(%s %s %s)' % (self.condition(depth - 1), rng.choice(['&&', '||']), self.condition(depth - 1))
        if rng.random() < .06:
            return '!(%s)' % self.condition(depth - 1)
        type = rng.choice(TYPES)
        compare = rng.choice(['<', '<=', '>', '>=', '==', '!='])
        return '(%s %s %s)' % (self.value(type, depth - 1), compare, self.value(type, depth - 1))

    def lines(self, returned):
        out = [line for _ in range(self.rng.randrange(4)) for line in self.statement(returned, 1)]
        return out + ['return ' + self.value(returned, 3)]

    def statement(self, returned, depth):
        """Lines that declare or change a variable, loop a few times, or leave the function under two conditions."""
        rng = self.rng
        self.count += 1
        name, kind = 'v%d' % self.count, rng.random()
        changeable = [(n, t) for n, t in self.names if re.fullmatch(r'v\d+', n)]
        if kind < .2 and depth > 0:
            size = len(self.names)
            inner = ['if (%s) { return %s }' % (self.condition(1), self.value(returned, 2))]
            inner += self.statement(returned, depth - 1)
            del self.names[size:]
            return ['if (%s) {' % self.condition(1)] + indented(inner) + ['}']
        if kind < .55 or kind < .7 and not changeable:
            type = rng.choice(TYPES)
            first = self.value(type, 2)
            self.names.append((name, type))
            return ['var %s: %s = %s' % (name, type, first)]
        if kind < .7:
            old, type = rng.choice(changeable)
            return ['if (%s) { %s = %s }' % (self.condition(1), old, self.value(type, 2))]
        type = rng.choice(['u8', 'u32', 'u64', 'i32'])
        if kind < .85:
            lines = ['var %s: [4]%s = { %s }' % (name, type, ', '.join(self.value(type, 1) for _ in range(4))),
                     '%s[%s & 3] = %s' % (name, self.value('u32', 1), self.value(type, 1))]
            self.names.append(('%s[%s & 3]' % (name, self.value('u32', 1)), type))
            return lines
        i, first = 'k%d' % self.count, self.value(type, 1)
        self.names += [(name, type), (i, 'u32')]
        step = self.value(type, 2)
        self.names.pop()
        return ['var %s: %s = %s' % (name, type, first),
                'for (var {0} = 0u32; {0} < {1}; {0}++) {{ {2} = {3} }}'.format(i, rng.randrange(1, 5), name, step)]


def changed(rng, body):
    """`body` with one operator replaced, or None. Masks of an index, divisors and loop ends stay as they are."""
    places = [(at.start(), old, new) for old, new in CHANGES for at in re.finditer(re.escape(old), body)]
    places = [p for p in places if not re.match(r' & 3\]| & 127\) \+ 1| \+ 1\)| [&<] \d+[);]', body[p[0]:])]
    if not places:
        return None
    at, old, new = rng.choice(places)
    return body[:at] + new + body[at + len(old):]


class Numbers:
    name = 'numbers'
    prelude = PRINT + WIDE

    def functions(self, rng):
        isWide = rng.random() < .3
        return [self.function(rng, number, isWide) for number in range(12)]

    def function(self, rng, number, isWide):
        params = []
        for name in 'ab':
            type = rng.choice(TYPES)
            w, first = width(type), None
            if not isWide:
                borders = [0, 0, 0, (1 << w) - 256, (1 << w) - 128, (1 << (w - 1)) - 128]
                first = 0 if w == 8 else rng.choice(borders + [(1 << rng.randrange(9, w + 1)) - 128])
            params.append((name, type, first))
        returned = rng.choice(TYPES)
        lines = Body(rng, [(name, type) for name, type, _ in params]).lines(returned)
        body = ''.join('  %s\n' % line for line in lines)
        head = 'fn %%s(%s) -> %s' % (', '.join('%s: %s' % (name, type) for name, type, _ in params), returned)
        source = head % ('q%d' % number) + ' {\n%s}\n' % body
        return Function(number, source, dict(params=params, returned=returned, head=head, body=body, isWide=isWide))

    def argument(self, param, at):
        """The parameter for run number `at`, an expression from 0 to 255."""
        _, type, first = param
        w = width(type)
        if first is None:
            return '@cast<%s>(wide(%s, %d))' % (type, at, w)
        if w == 8:
            return '@cast<%s>(%s)' % (type, at)
        return '@cast<%s>(@cast<%s>(%s) + %s)' % (type, unsigned(type), at, literal(first, unsigned(type)))

    def allowed(self, params):
        """The `requires` that limits the parameters to the values of the runs."""
        parts = []
        for name, type, first in params:
            if first is not None and width(type) > 8:
                bits = name if type[0] == 'u' else '@cast<%s>(%s)' % (unsigned(type), name)
                parts.append('@cast<%s>(%s - %s) < 256' % (unsigned(type), bits, literal(first, unsigned(type))))
        return ' && '.join(parts) or 'true'

    def probe(self, functions):
        """Prints the lowest and the highest result, all bits that are ever set, and those that always are."""
        text = self.prelude
        for f in functions:
            u = unsigned(f.data['returned'])
            text += f.source + '''fn m%d() {
  var low = q%d(%s)
  var high = low
  var some: %s = 0
  var all: %s = %s
  for (var x = 0u32; x < 256; x++) { for (var y = 0u32; y < 256; y++) {
    const z = q%d(%s)
    if (z < low) { low = z }
    if (z > high) { high = z }
    some = @cast<%s>(some | @cast<%s>(z))
    all = @cast<%s>(all & @cast<%s>(z))
  } }
  put(%d)
  put(@cast<u128>(@cast<%s>(low)))
  put(@cast<u128>(@cast<%s>(high)))
  put(@cast<u128>(some))
  put(@cast<u128>(all))
  newLine()
}
''' % (f.number, f.number, self.arguments(f, '0u32', '0u32'), u, u, literal(-1, u), f.number,
       self.arguments(f, 'x', 'y'), u, u, u, u, f.number, u, u)
        return text + 'fn main() -> i32 {\n%s  return 0\n}\n' % ''.join('  m%d()\n' % f.number for f in functions)

    def arguments(self, function, x, y):
        return ', '.join(self.argument(p, at) for p, at in zip(function.data['params'], (x, y)))

    def claims(self, rng, functions, rows):
        out = []
        for f in functions:
            (low, high, some, all), type = rows[f.number], f.data['returned']
            u, full = unsigned(type), (1 << width(type)) - 1
            bits = 'result' if type[0] == 'u' else '@cast<%s>(result)' % u
            facts = ['result >= %s && result <= %s' % (literal(low, type), literal(high, type))]
            if low != high:
                facts += ['result != ' + literal(low, type), 'result < ' + literal(high, type)]
            if some != full:
                facts.append('(%s | %s) == %s' % (bits, literal(some, u), literal(some, u)))
            if all != 0:
                facts.append('(%s & %s) == %s' % (bits, literal(all, u), literal(all, u)))
            if some != 0:
                bit = rng.choice([k for k in range(width(type)) if some >> k & 1])
                facts.append('(%s >> %d & 1) == 0' % (bits, bit))
            other = changed(rng, f.data['body'])
            if other:
                facts.append('result == other(a, b)')
            for k, fact in enumerate(facts):
                out.append(self.claim(f, 'c%d_%d' % (f.number, k), fact, other))
        return out

    def claim(self, f, name, fact, other):
        extra = ''
        if 'other(' in fact:
            fact = fact.replace('other(', 'other_%s(' % name)
            extra = f.data['head'] % ('other_' + name) + ' {\n%s}\n' % other
        allowed = self.allowed(f.data['params'])
        clause = '' if allowed == 'true' else '  requires { %s }\n' % allowed
        source = '%s%s\n%s  ensures { %s }\n{\n%s}\n' % (extra, f.data['head'] % name, clause, fact, f.data['body'])
        return Claim(name, source, f, fact, allowed, isExact=not f.data['isWide'])

    def trial(self, claim):
        params = claim.function.data['params']
        setup = ''.join('    const %s: %s = %s\n' % (p[0], p[1], self.argument(p, at)) for p, at in zip(params, 'xy'))
        return '''  var bad = 0u32
  for (var x = 0u32; x < 256; x++) { for (var y = 0u32; y < 256; y++) {
%s    const result = %s(a, b)
    if (!(%s)) { bad++ }
  } }
  return bad
''' % (setup, claim.name, claim.ensures)

    def inputs(self, claim, values):
        lines = ['const %s: %s = %s' % (name, type, literal(int(values.get(name, 0)), type))
                 for name, type, _ in claim.function.data['params']]
        return lines + ['const result = %s(a, b)' % claim.name]
