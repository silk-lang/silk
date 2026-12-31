#!/usr/bin/env python3
"""Check every input of small u8 functions directly from one Silk source file.

See docs/verification-validation.md for the grammar, assumptions and exit codes.
This checker deliberately shares no parser, lowering or solver with Silk.
"""
import argparse
from collections.abc import Callable
from dataclasses import dataclass
import hashlib
from itertools import product
import operator
from pathlib import Path
import re
import sys

import common


COMPARE = {'==': operator.eq, '!=': operator.ne, '<': operator.lt, '<=': operator.le,
           '>': operator.gt, '>=': operator.ge}
BITS = {'&': operator.and_, '|': operator.or_, '^': operator.xor}
# Include every character. In particular, never skip an unfamiliar source token.
TOKEN = re.compile(r'[a-zA-Z0-9_]+|->|==|!=|<=|>=|&&|[ \t\r\n]+|.', re.ASCII)
RESERVED = {'const', 'fn', 'u8', 'result', 'requires', 'ensures', 'return', 'true', 'false', 'main'}


@dataclass(frozen=True)
class Function:
    params: tuple[str, ...]
    requires: Callable
    body: Callable
    ensures: Callable


class Parser:
    def __init__(self, source):
        self.words = (word for word in TOKEN.findall(source.decode('ascii')) if word[0] not in ' \t\r\n')
        self.word = next(self.words, None)

    def take(self, word):
        if self.word != word:
            return False
        self.word = next(self.words, None)
        return True

    def need(self, word):
        if not self.take(word):
            raise ValueError(f'expected {word!r}, found {self.word!r}')

    def name(self):
        name = self.word
        if not name or name in RESERVED or not re.fullmatch('[A-Za-z][A-Za-z0-9_]*', name):
            raise ValueError(f'unsupported name {name!r}')
        self.need(name)
        return name

    def atom(self, names):
        word = self.word
        if word in names:
            self.need(word)
            return operator.itemgetter(names.index(word))
        if word and re.fullmatch('0|[1-9][0-9]{0,2}', word) and int(word) <= 255:
            self.need(word)
            number = int(word)
            return lambda row: number
        raise ValueError(f'expected a byte or bound variable, found {word!r}')

    def relation(self, names, left):
        op = COMPARE.get(self.word)
        if op is None:
            raise ValueError(f'expected a comparison, found {self.word!r}')
        self.need(self.word)
        right = self.atom(names)
        return lambda row: op(left(row), right(row))

    def predicate(self, names):
        self.need('{')
        terms = []
        while True:
            terms.append(self.relation(names, self.atom(names)))
            if not self.take('&&'):
                break
        self.need('}')
        return lambda row: all(term(row) for term in terms)

    def expression(self, names):
        left = self.atom(names)
        if self.word in COMPARE:
            test = self.relation(names, left)
            self.need('?')
            yes = self.atom(names)
            self.need(':')
            no = self.atom(names)
            return lambda row: yes(row) if test(row) else no(row)
        if self.word in BITS:
            op = BITS[self.word]
            self.need(self.word)
            right = self.atom(names)
            return lambda row: op(left(row), right(row))
        return left

    def parse(self):
        functions = {}
        while self.word is not None:
            self.take('const')
            self.need('fn')
            name = self.name()
            if name in functions:
                raise ValueError(f'duplicate function {name}')
            self.need('(')
            params = []
            if not self.take(')'):
                while True:
                    param = self.name()
                    if param in params or len(params) >= 2:
                        raise ValueError('expected at most two distinct parameters')
                    params.append(param)
                    self.need(':')
                    self.need('u8')
                    if self.take(')'):
                        break
                    self.need(',')
            self.need('->')
            self.need('u8')
            requires = self.predicate(params) if self.take('requires') else lambda row: True
            self.need('ensures')
            ensures = self.predicate(params + ['result'])
            self.need('{')
            self.need('return')
            body = self.expression(params)
            self.need('}')
            functions['main.' + name] = Function(tuple(params), requires, body, ensures)
        if not functions:
            raise ValueError('no functions')
        return functions


def evaluate(fn):
    legal, violations, first = 0, 0, None
    for row in product(range(256), repeat=len(fn.params)):
        if not fn.requires(row):
            continue
        legal += 1
        result = fn.body(row)
        if not fn.ensures((*row, result)):
            violations += 1
            if first is None:
                first = dict(zip((*fn.params, 'result'), (*row, result), strict=True))
    return legal, violations, first


def check(silk, source):
    functions = Parser(source).parse()
    # Both readers see the same snapshot, even if the original is being edited.
    entry = Path(common.TEMP) / 'main.silk'
    entry.write_bytes(source)
    run = common.verify(silk, entry, '--audit', '--check-solver')
    answers = common.outcomes(run.text)
    if sorted(name for _, name in answers) != sorted(functions) or re.search(r'ms\s+cached\s', run.text):
        raise ValueError(f'expected one fresh answer per function\n{run.text}')
    disagreement = failed = empty = False
    for verdict, name in sorted(answers):
        legal, violations, witness = evaluate(functions[name])
        print(f'{name}  Silk {verdict}  {legal} legal inputs  {violations} violations')
        if witness is not None:
            print('  ' + ', '.join(f'{key} = {value}' for key, value in witness.items()))
        empty |= legal == 0
        failed |= violations > 0
        if legal and verdict in ('proved', 'failed'):
            disagreement |= (verdict == 'proved') != (violations == 0)
    if disagreement:
        print('Silk and direct evaluation disagree', file=sys.stderr)
        return 2
    if empty:
        raise ValueError('a precondition admits no input')
    if any(v not in ('proved', 'failed') for v, _ in answers) or run.code != int(failed):
        raise ValueError(f'incomplete verification\n{run.text}')
    if failed:
        return 1
    models = re.findall(r'^(\d+) reachability models confirmed, 0 unconfirmed$', run.text, re.M)
    if models != [str(len(functions))]:
        raise ValueError('missing reachability evidence')
    unit = 'contract' if len(functions) == 1 else 'contracts'
    print(f'Confirmed {len(functions)} {unit} for source SHA-256 {hashlib.sha256(source).hexdigest()}')
    return 0


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('silk')
    parser.add_argument('file', type=Path)
    args = parser.parse_args()
    try:
        sys.exit(check(args.silk, args.file.read_bytes()))
    except (ValueError, OSError) as error:
        print(f'Unconfirmed. {error}', file=sys.stderr)
        sys.exit(3)
