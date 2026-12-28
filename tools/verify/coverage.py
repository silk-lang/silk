#!/usr/bin/env python3
"""Counts the functions with a contract, and tries which functions of a file are proved as they stand.

    tools/verify/coverage.py path/to/silk [--files N]
    tools/verify/coverage.py path/to/silk --try FILE [--budget N]

Without --try: how many functions of the library and of the compiler have a contract, how many contain `unsafe`,
and the files with the most uses of `unsafe` and no contract at all (--files says how many of them). This is
counted from the text, without test blocks, and nothing is proved. Exit status 0.

With --try: every function of FILE without a contract gets `ensures { true }` on a copy, and verify runs on it.
What is "proved" is free of null, of accesses outside an object and of panics for all arguments, as it stands.
"partial" is the same for calls that return. FILE is a path below stdlib/ or compiler/src/. Printed is a line for
each function that is not proved, with the first reason, and one line with the sums. "Conditional" has no reason of
its own: it calls a function whose contract is not proved. Three things to know:
- A generic function, or one that nothing uses, is not proved but "not checked", or it is not counted at all.
- Functions inside the file see each other only through `ensures { true }`, so an inner function can break a
  caller that is fine today. "Unknown" does not mean wrong. "Failed" shows arguments that make it panic, which
  often is just what the function promises for a bad index.
- A function that the compiler refuses with a contract is left out and named.
Exit status: 0 when verify gave an answer, whatever it is; 1 when it did not.
"""
import argparse
import collections
import os
import re
import shutil
import sys

import common
from mutate import COMPILER, COMPILER_BUDGET, ENTRIES, LIBRARY, area_of, blank, closing, functions

NEVER = {'main', 'drop'}  # a contract on these is refused
ROUNDS = 8  # how often to leave out what is refused and ask again
UNSAFE = re.compile(r'\bunsafe\b')
IS_TEST = re.compile(r'tests?\.silk$|/tests/|_test')


def blocks(code, header):
    """[(start, end)] of the blocks behind each match of `header`, which ends in the opening brace."""
    found = []
    for m in re.finditer(header, code):
        try:
            found.append((m.start(), closing(code, m.end() - 1)))
        except ValueError:
            pass
    return found


def inside(place, spans):
    return any(start <= place <= end for start, end in spans)


def silk_files(area):
    base = common.STDLIB if area == LIBRARY else os.path.join(common.REPO, COMPILER)
    for folder, _, names in os.walk(base):
        for name in names:
            if name.endswith('.silk'):
                path = os.path.join(folder, name)
                yield area + '/' + os.path.relpath(path, base).replace(os.sep, '/'), path


def count(area, most):
    total, bare = collections.Counter(), []
    for file, path in silk_files(area):
        with open(path) as f:
            text = f.read()
        code = blank(text)
        tests = blocks(code, r'(?m)^test\b[^{\n]*\{')
        here = collections.Counter(files=1)
        for function in functions(text):
            if inside(function.body, tests):
                continue
            uses = len(UNSAFE.findall(code[function.header:function.end]))
            here['functions'] += 1
            here['uses'] += uses
            here['unsafe'] += uses > 0
            here['contracts'] += function.has_clause
            here['both'] += function.has_clause and uses > 0
        total += here
        if here['uses'] and not here['contracts'] and not IS_TEST.search(file):
            bare.append((here['uses'], file))
    print('%s: %d files, %d functions, %d with a contract' % (
        area, total['files'], total['functions'], total['contracts']))
    print('  %d functions with unsafe (%d uses), %d of them with a contract' % (
        total['unsafe'], total['uses'], total['both']))
    print('  %d files with unsafe and no contract; the most uses:' % len(bare))
    for uses, file in sorted(bare, reverse=True)[:most]:
        print('    %4d  %s' % (uses, file))


def with_contracts(text, skip):
    """The text with `ensures { true }` on each function that has no contract. Returns it and the number of them."""
    code = blank(text)
    # The methods of an interface have no body of their own to prove, and tests are never proved.
    outside = blocks(code, r'(?m)^test\b[^{\n]*\{|^[^\n]*\binterface \w+[^{\n]*\{')
    number = 0
    for function in reversed(list(functions(text))):
        header = code[function.header:function.body]
        if function.has_clause or function.name in skip or inside(function.body, outside):
            continue
        if re.search(r'\bresult\b', header):  # the name of a parameter that a contract cannot have
            continue
        text = text[:function.body].rstrip() + ' ensures { true } ' + text[function.body:]
        number += 1
    return text, number


def refused(text, output, file):
    """The names of the functions that an error of the front end points into."""
    lines = {int(line) for line in re.findall(re.escape(file) + r':(\d+):\d+(?:-\S+)?: error\[', output)}
    names = set()
    for function in functions(text):
        first, last = (text.count('\n', 0, at) + 1 for at in (function.header, function.end))
        if any(first <= line <= last for line in lines):
            names.add(function.name)
    return names


def module_of(file):
    name = file[len(area_of(file)) + 1:-len('.silk')].replace('/', '.')
    name = name[:-len('.mod')] if name.endswith('.mod') else name
    return ('std.' if area_of(file) == LIBRARY else '') + name + '.'


def try_file(silk, file, budget):
    area = area_of(file)
    if file not in dict(silk_files(area)):
        sys.exit('No such file below stdlib/ or compiler/src/: ' + file)
    copy = os.path.join(common.TEMP, 'copy')
    shutil.copytree(common.STDLIB, os.path.join(copy, LIBRARY))
    if area == COMPILER:
        shutil.copytree(os.path.join(common.REPO, COMPILER), os.path.join(copy, COMPILER))
    path = os.path.join(copy, file)
    with open(path) as f:
        original = f.read()

    options = ['--filter', module_of(file)]
    budget = budget or (COMPILER_BUDGET if area == COMPILER else None)
    options += ['--budget', str(budget)] if budget else []
    skip = set(NEVER)
    for _ in range(ROUNDS):
        text, number = with_contracts(original, skip)
        with open(path, 'w') as f:
            f.write(text)
        result = common.verify(silk, os.path.join(copy, ENTRIES[area]), *options, root=os.path.join(copy, area),
                               stdlib=os.path.join(copy, LIBRARY), timeout=600)
        if result.code == common.HANG:
            print('%s: verify did not end in 10 minutes' % file)
            return 1
        more = refused(text, result.text, file) - skip
        if not more:
            break
        skip |= more
    found = common.outcomes(result.text)
    if common.crashed(result) or common.codes(result.text) or not found:
        print(result.text.strip()[-2000:])
        print('%s: no answer from verify' % file)
        return 1
    show(file, result.text.replace(copy + '/', ''), found, number, skip - NEVER)
    return 0


def show(file, output, found, number, left_out):
    reasons = {}
    # An error is followed by the line that names its contract.
    for reason, contract in re.findall(r'(?m)^(\S+: error: .*)\n(?:(?!\S+: error).*\n)*?  in the contract of `([^`]*)`',
                                       output):
        reasons.setdefault(contract, reason)
    for outcome, contract in found:
        if outcome not in ('proved', 'partial'):
            print('%-12s %s' % (outcome, contract))
            if contract in reasons:
                print('             ' + reasons[contract][:300])
    if left_out:
        print('left out, refused with a contract: ' + ', '.join(sorted(left_out)))
    count_of = collections.Counter(outcome for outcome, _ in found)
    print('%s: %d functions got a contract; of %d contracts that verify reached: %s' % (
        file, number, len(found), ', '.join('%d %s' % (n, outcome) for outcome, n in count_of.most_common())))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='the compiler to ask')
    parser.add_argument('--try', dest='file', metavar='FILE', help='for example stdlib/os/fs.silk')
    parser.add_argument('--files', type=int, default=10, metavar='N', help='how many files without contracts to name')
    parser.add_argument('--budget', type=int, metavar='N', help='budget of silk verify, with --try')
    options = parser.parse_args()
    if not os.access(options.silk, os.X_OK):
        parser.error('no such compiler: ' + options.silk)
    if options.file:
        file = options.file
        if os.path.exists(file):
            file = os.path.relpath(os.path.realpath(file), os.path.realpath(common.REPO))
        return try_file(os.path.abspath(options.silk), file.replace(os.sep, '/'), options.budget)
    count(LIBRARY, options.files)
    count(COMPILER, options.files)
    return 0


if __name__ == '__main__':
    sys.exit(main())
