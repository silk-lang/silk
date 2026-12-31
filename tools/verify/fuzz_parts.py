"""What the program fuzzers share. `fuzz_programs.py` is the tool; this file is not run on its own.

Each kind of program is a class with these members:
  name                         the word for --kind
  prelude                      Silk source that all its programs start with
  functions(rng)               random functions, a list of `Function`
  probe(functions)             Silk source whose main prints one line for each function: its number, then numbers
  claims(rng, functions, rows) contracts on these functions, a list of `Claim`; rows[number] is what the probe printed
  trial(claim)                 the body of a Silk function that calls the claim's function with many inputs and
                               returns how often the contract was broken
  inputs(claim, values)        Silk statements that set up the inputs of a counterexample and end with
                               `const result = ...`, or None when they cannot be set up
"""
import dataclasses

PRINT = '''extern fn putchar(c: i32) -> i32
fn number(x: u128) {
  if (x >= 10) { number(x / 10) }
  _ = unsafe { putchar(@cast<i32>(x % 10) + 48) }
}
fn put(x: u128) {
  number(x)
  _ = unsafe { putchar(32) }
}
fn newLine() { _ = unsafe { putchar(10) } }
'''


@dataclasses.dataclass
class Function:
    number: int
    source: str  # the text of the function as the probe holds it
    data: object = None  # what its kind needs to write contracts for it


@dataclasses.dataclass
class Claim:
    name: str
    source: str  # the function with its contract, and what only it needs
    function: Function
    ensures: str  # the condition as a run evaluates it, with names for the old values
    requires: str = 'true'
    isExact: bool = False  # the trial goes through every input that `requires` allows


def literal(value, type):
    """An expression of the integer type `type`, such as 'i16', with the low bits of `value`."""
    width = int(type[1:])
    carrier = 'u%d' % max(32, width)
    text = '%d%s' % (value % (1 << width), carrier)
    return text if type == carrier else '@cast<%s>(%s)' % (type, text)


def indented(lines):
    return ['  ' + line for line in lines]


class Statements:
    """Random statements. A subclass gives `simple()`, a table of (weight, function that returns lines), and
    `condition()`. `scopes` are the lists of names that a block may add to."""
    mostLoops = 2

    def __init__(self, rng, *scopes):
        self.rng, self.scopes, self.names, self.loops = rng, scopes, 0, 0

    def name(self, prefix):
        self.names += 1
        return '%s%d' % (prefix, self.names)

    def pick(self, table):
        return self.rng.choices([make for _, make in table], [weight for weight, _ in table])[0]()

    def block(self, depth, loop):
        """The lines of a nested block. Names that it declares are forgotten again."""
        sizes = [len(names) for names in self.scopes]
        lines = [line for _ in range(self.rng.randrange(1, 4)) for line in self.statement(depth, loop)]
        for names, size in zip(self.scopes, sizes):
            del names[size:]
        return indented(lines)

    def statement(self, depth, loop=''):
        """`loop` is '' outside of a loop, 'for', or 'while' for one where `continue` is left out."""
        table = list(self.simple())
        if loop:
            exits = ['break', 'continue'] if loop == 'for' else ['break']
            table.append((4, lambda: ['if (%s) { %s }' % (self.condition(), self.rng.choice(exits))]))
        if depth > 0:
            table.append((8, lambda: self.branch(depth, loop)))
            if self.loops < self.mostLoops:
                table.append((10, lambda: self.loop(depth)))
        return self.pick(table)

    def branch(self, depth, loop):
        lines = ['if (%s) {' % self.condition()] + self.block(depth - 1, loop)
        if self.rng.random() < .5:
            lines += ['} else {'] + self.block(depth - 1, loop)
        return lines + ['}']

    def loop(self, depth):
        """A loop of at most seven turns. Its clauses say nothing about what the body changes."""
        self.loops += 1
        i, end, kind = self.name('k'), self.name('m'), self.rng.random()
        lines = ['const %s = %s & 7' % (end, self.rng.choice(['n', 'i', '(n + i)']))]
        if kind < .2:
            head = ['var %s = %s' % (i, end), 'while (%s != 0) decreases { %s } {' % (i, i), '  %s -= 1' % i]
        else:
            ends = ' decreases { %s - %s }' % (end, i) if kind < .85 else ''
            head = ['for (var {0} = 0u32; {0} < {1}; {0}++) invariant {{ {0} <= {1} }}{2} {{'.format(i, end, ends)]
        self.scopes[0].append(i)
        lines += head + self.block(depth - 1, 'while' if kind < .2 else 'for') + ['}']
        self.scopes[0].remove(i)
        return lines
