#!/usr/bin/env python3
"""Changes one token of a function at a time and asks `silk verify` whether a contract notices.

    tools/verify/mutate.py path/to/silk [--only TEXT] [--max N] [--jobs N] [--all] [--list] [--budget N] [--seed N]

A change that is still proved ("survives") is either an equivalent program or something that the contract does
not say. Read the survivors with --list: a wrong program among them shows a clause that is missing.

What is changed: every function with a contract that has a body, and the functions of SPOKEN_ABOUT below, which
have no contract of their own but stand in the contract of another function. Clauses are never changed.

By default the functions of the standard library, with at most 5 changes for each: about a minute. --all also takes
the compiler, with the budget that its contracts need, and up to 10 changes for each function: a few minutes.
--only keeps the functions whose name (`encoding/hex.decode`) contains TEXT, in the library and the compiler. The
choice of changes is reproducible on the same sources. --seed rotates both the kinds of changes and the
sites within each kind. Omit it to repeat the original selection.

The checkout is copied to a temp folder and only the copy is changed.

Output: a line for each function with "survived of tried", then one line with the sums. A change that does not
compile is not counted. Each timeout lists the file, line and edit, even without --list. Its verdict is unknown.
Exit status: 0 when the unchanged sources are proved, whatever survives; 1 when they are not, or nothing matches.
"""
import argparse
import collections
import concurrent.futures
import os
import queue
import random
import re
import shutil
import sys

import common

LIBRARY, COMPILER = 'stdlib', 'compiler/src'
ENTRIES = {LIBRARY: 'stdlib/tests.silk', COMPILER: 'compiler/src/main.silk'}
COMPILER_BUDGET = 30000000

# Functions that only the contract of another function speaks about.
SPOKEN_ABOUT = {
    'stdlib/collections/hashmap.silk': 'allocateTable',
    'stdlib/encoding/endian_be.silk': 'writeU16Be writeU32Be writeU64Be',
    'stdlib/encoding/endian_le.silk': 'writeU16Le writeU32Le writeU64Le',
    'stdlib/encoding/hex.silk': 'digit',
    'stdlib/io/blocking.silk': 'readFd writeFd writeSpecial writeStdout writeStderr',
    'stdlib/io/evented.silk': 'readFd writeFd writeStdout writeStderr readFdImpl writeFdImpl',
    'stdlib/io/mock.silk': 'readFd writeFd writeStdout writeStderr',
    'stdlib/simd/bytes.silk': 'window lastWord marks',
    'stdlib/simd/swar.silk': 'eqByteExact inAsciiRange lessBytes addBytes subtractBytes whitespace identifier',
    'stdlib/text/scan.silk': 'isWsScalar isIdentScalar',
    'stdlib/text/utf8.silk': 'decode',
    'compiler/src/backend/aarch64_encode.silk': 'patchAdrp21Pages patchAdd12',
    'compiler/src/backend/ssa_dead_stores.silk': 'pieces',
    'compiler/src/backend/ssa_folding.silk': 'evaluate masked signExtended holds floatHolds i64MulHi u64MulHi',
    'compiler/src/c/lower_data.silk': 'narrowDouble',
    'compiler/src/driver/heap.silk': 'classSize',
    'compiler/src/driver/macho_link.silk': 'encodeChainedBind',
}

COMMENT_OR_STRING = re.compile(r'''//[^\n]*|"(?:\\.|[^"\\\n])*"|'(?:\\[^\n]{1,3}?|[^'\\\n])\'''')
CLAUSE = re.compile(r'\s*(requires|ensures)\b[^{]*')
CLAUSE_IN_LINE = re.compile(r'[^{\n]*\b(requires|ensures)\b[^{]*')

Function = collections.namedtuple('Function', 'name header has_clause body end')
Change = collections.namedtuple('Change', 'kind start end new')


def blank(text):
    """The text with spaces in place of comments and literals. Every other character stays where it is."""
    return COMMENT_OR_STRING.sub(lambda m: ' ' * len(m.group()), text)


def closing(text, at):
    """The place of the bracket that closes the one at `at`."""
    opens, closes = text[at], {'{': '}', '(': ')', '<': '>'}[text[at]]
    depth = 0
    for i in range(at, len(text)):
        depth += (text[i] == opens) - (text[i] == closes)
        if depth == 0:
            return i
    raise ValueError('a bracket is never closed')


def functions(text):
    """The functions of a file that have a body. `body` and `end` are the places of its two braces."""
    code = blank(text)
    for m in re.finditer(r'(?m)^[^\n]*?\bfn (\w+)', code):
        if re.match(r'\s*(test|extern)\b', m.group()):
            continue
        i = m.end()
        try:
            if code[i:i + 1] == '<':
                i = closing(code.replace('->', '  '), i) + 1
            if code[i:i + 1] != '(':
                continue
            found = _behind_parameters(code, closing(code, i) + 1)
        except ValueError:
            continue
        if found:
            yield Function(m.group(1), m.start(), *found)


def _behind_parameters(code, i):
    """(has a clause, place of the body, its end) of the function whose parameters end at `i`, or None."""
    has_clause = False
    while i < len(code):
        clause = CLAUSE.match(code, i) or CLAUSE_IN_LINE.match(code, i)
        if clause:
            has_clause = True
            i = closing(code, clause.end()) + 1
        elif code[i] == '{':
            return has_clause, i, closing(code, i)
        elif code[i] == '\n' and not re.match(r'\s*(\{|requires|ensures)', code[i:i + 400]):
            return None
        else:
            i += 1
    return None


SWAPS = [
    ('compare', '< <=, <= <, > >=, >= >, == !=, != =='),
    ('operator', '+ -, - +, & |, | &, << >>, >> <<, / *, % /, * +'),
    ('logic', '&& ||, || &&'),
]
BUILTINS = [('@addOverflow', '@subOverflow'), ('@subOverflow', '@addOverflow'), ('@mulOverflow', '@addOverflow'),
            ('@clz', '@ctz'), ('@ctz', '@clz'), ('ctz64', 'clz64')]
NUMBER = re.compile(r"(?<![\w.])(0[xX][0-9a-fA-F']+?|\d+)((?:[ui]\d+|usize)?)\b(?!\.\d)")
NARROWER = {'u64': 'u32', 'usize': 'u32', 'i64': 'i32', 'u32': 'u16', 'u16': 'u8', 'i32': 'i16'}


def changes(text, function):
    """Every change of one token in the body of a function."""
    code = blank(text)
    for m in list(re.finditer(r'\b(invariant|decreases) \{', code[function.body:function.end])):
        start = function.body + m.start()
        end = closing(code, function.body + m.end() - 1) + 1
        code = code[:start] + ' ' * (end - start) + code[end:]
    body = code[:function.end]

    def each(pattern):
        return re.compile(pattern).finditer(body, function.body)

    for kind, pairs in SWAPS:
        for old, new in (pair.split() for pair in pairs.split(', ')):
            for m in each('(?<= )' + re.escape(old) + '(?= )'):
                yield Change(kind, m.start(), m.end(), new)
    for old, new in BUILTINS:
        for m in each(re.escape(old) + r'\b'):
            yield Change('builtin', m.start(), m.end(), new)
    for m in NUMBER.finditer(body, function.body):
        digits = m.group(1).replace("'", '')
        other = hex(int(digits, 16) - 1) if digits[:2] in ('0x', '0X') else str(int(digits) + 1)
        yield Change('constant', m.start(), m.end(), other + m.group(2))
    for m in each(r'\bif \('):
        yield Change('branch', m.end(), closing(code, m.end() - 1), 'false')
    for m in each(r'@cast<(\w+)>\('):
        if m.group(1) in NARROWER:
            end = closing(code, m.end() - 1)
            inner = '@cast<%s>(@cast<%s>(%s)' % (m.group(1), NARROWER[m.group(1)], text[m.end():end])
            yield Change('width', m.start(), end, inner)
    for m in each(r'(?<!\.)\b\w+(\+\+|--)(?=[;\s)])'):
        yield Change('step', m.start(1), m.end(1), ' += 2' if m.group(1) == '++' else ' -= 2')
    for m in each(r'(?m)^[ \t]+([\w.\[\]*]+ [+\-|]?= [^\n{]*)$'):
        yield Change('drop', m.start(1), m.end(1), '')


def choose(text, function, label, most, seed=None):
    """At most `most` changes, in turn from each kind, so that no kind crowds out the others."""
    kinds = collections.OrderedDict()
    for change in changes(text, function):
        kinds.setdefault(change.kind, []).append(change)
    groups = list(kinds.values())
    sample = random.Random(f'{seed}:{label}') if seed is not None else None
    if sample:
        sample.shuffle(groups)
    for same in groups:
        (sample or random.Random(label)).shuffle(same)
    order = []
    while any(groups):
        order += [same.pop() for same in groups if same]
    return order[:most]


class Tree:
    """A copy of the sources that one job changes."""

    def __init__(self, number, options):
        self.silk, self.options = os.path.abspath(options.silk), options
        self.path = os.path.join(common.TEMP, 'tree%d' % number)
        shutil.copytree(common.STDLIB, os.path.join(self.path, LIBRARY))
        shutil.copytree(os.path.join(common.REPO, COMPILER), os.path.join(self.path, COMPILER))

    def prove(self, entry, edit=None):
        """(exit status, number of partial contracts) or 'invalid' when it does not compile, or HANG."""
        area = area_of(entry)
        command = [self.silk, 'verify', '--stdlib', os.path.join(self.path, LIBRARY),
                   '--root', os.path.join(self.path, area), '--cache-dir', os.path.join(self.path, 'cache')]
        budget = self.options.budget or (COMPILER_BUDGET if area == COMPILER else None)
        command += ['--budget', str(budget)] if budget else []
        result = common.start(command + [os.path.join(self.path, entry)], timeout=60)
        if result.code == common.HANG:
            return common.HANG
        if common.crashed(result):
            raise RuntimeError(f'compiler exited {result.code} on {edit or entry}: {result.text[-500:]}')
        if common.codes(result.text) or not re.search(r'\d+ contracts?:', result.text):
            return 'invalid'
        # "Not checked" and "conditional" end with 0 too, but then a contract has not noticed anything.
        open_ones = re.search(r'\d+ (not checked|conditional)', result.text)
        return result.code or (1 if open_ones else 0), sum(map(int, re.findall(r'(\d+) partial', result.text)))

    def try_change(self, file, entry, base, change):
        """'caught', 'survived', 'invalid' or 'timeout'."""
        path = os.path.join(self.path, file)
        with open(path) as f:
            text = f.read()
        try:
            with open(path, 'w') as f:
                f.write(text[:change.start] + change.new + text[change.end:])
            found = self.prove(entry, f'{file}:{describe(text, change)}')
        finally:
            with open(path, 'w') as f:
                f.write(text)
        if found == common.HANG:
            return 'timeout'
        if found == 'invalid':
            return found
        return 'survived' if found[0] == 0 and found[1] <= base[1] else 'caught'


def area_of(file):
    return COMPILER if file.startswith(COMPILER) else LIBRARY


def short_name(file):
    return file[len(area_of(file)) + 1:-len('.silk')]


def targets(options):
    """{file: (text, [(label, function)])} of what is changed."""
    found = collections.OrderedDict()
    for area in (LIBRARY, COMPILER) if options.all or options.only else (LIBRARY,):
        base = common.STDLIB if area == LIBRARY else os.path.join(common.REPO, COMPILER)
        for folder, folders, names in os.walk(base):
            folders.sort()
            for name in sorted(names):
                if not name.endswith('.silk'):
                    continue
                path = os.path.join(folder, name)
                file = area + '/' + os.path.relpath(path, base).replace(os.sep, '/')
                with open(path) as f:
                    text = f.read()
                chosen = targets_of(file, text, options.only)
                if chosen:
                    found[file] = text, chosen
    return found


def targets_of(file, text, only):
    extra = SPOKEN_ABOUT.get(file, '').split()
    if not extra and not re.search(r'\b(requires|ensures)\b', text):
        return []
    seen, chosen = collections.Counter(), []
    for function in functions(text):
        has_body = text[function.body + 1:function.end].strip()
        if not has_body or not function.has_clause and function.name not in extra:
            continue
        seen[function.name] += 1
        number = '' if seen[function.name] == 1 else '#%d' % seen[function.name]
        label = short_name(file) + '.' + function.name + number
        if only in label:
            chosen.append((label, function))
    return chosen


def entry_of(tree, file):
    """The file itself if that proves something and leaves nothing open, otherwise the main file of its area."""
    for entry in (file, ENTRIES[area_of(file)]):
        base = tree.prove(entry)
        if base not in (common.HANG, 'invalid') and base[0] == 0:
            return entry, base
    return None, None


def describe(text, change):
    first, last = text.rfind('\n', 0, change.start) + 1, text.find('\n', change.end)
    old = text[first:last].strip()
    new = (text[first:change.start] + change.new + text[change.end:last]).strip()
    return '%d: %s   =>   %s' % (text.count('\n', 0, change.start) + 1, old, new or '(nothing)')


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', help='the compiler to ask')
    parser.add_argument('--only', default='', metavar='TEXT', help='only functions whose name contains TEXT')
    parser.add_argument('--seed', type=int, metavar='N', help='sample a different set of changes')
    parser.add_argument('--max', type=int, metavar='N',
                        help='at most N changes for each function (5, or 10 with --all)')
    parser.add_argument('--jobs', type=int, default=min(4, os.cpu_count() or 1), metavar='N')
    parser.add_argument('--all', action='store_true', help='the compiler too, and more changes: a few minutes')
    parser.add_argument('--list', action='store_true', help='show the changes that survive')
    parser.add_argument('--budget', type=int, metavar='N', help='budget of silk verify')
    options = parser.parse_args()
    if not os.access(options.silk, os.X_OK):
        parser.error('no such compiler: ' + options.silk)
    most = options.max or (10 if options.all else 5)

    found = targets(options)
    if not found:
        print('No function matches.')
        return 1
    trees = queue.Queue()
    for number in range(options.jobs):
        trees.put(Tree(number, options))

    def with_tree(work, *arguments):
        tree = trees.get()
        try:
            return work(tree, *arguments)
        finally:
            trees.put(tree)

    unproved, rows = [], []
    with concurrent.futures.ThreadPoolExecutor(options.jobs) as pool:
        entries = {file: pool.submit(with_tree, entry_of, file) for file in found}
        for file, (text, chosen) in found.items():
            entry, base = entries[file].result()
            if not entry:
                unproved.append(file)
                continue
            for label, function in chosen:
                tried = [(change, pool.submit(with_tree, Tree.try_change, file, entry, base, change))
                         for change in choose(text, function, label, most, options.seed)]
                if tried:
                    rows.append((file, text, label, tried))
        total = report(rows, options.list)

    for file in unproved:
        print('not proved as it stands, so not tried: ' + file)
    print('%d functions in %d files: %d changes, %d caught, %d survived, %d timeouts (%d did not compile)' % (
        len(rows), len({row[0] for row in rows}), total['caught'] + total['survived'] + total['timeout'],
        total['caught'], total['survived'], total['timeout'], total['invalid']))
    return 1 if unproved else 0


def report(rows, with_changes):
    """Prints a line for each function as soon as it is done. Returns how often each answer came."""
    total = collections.Counter()
    for file, text, label, tried in rows:
        answers = [(change, answer.result()) for change, answer in tried]
        count = collections.Counter(answer for _, answer in answers)
        total += count
        print('%3d of %3d  %s' % (count['survived'], len(answers) - count['invalid'], label), flush=True)
        for change, answer in answers:
            if answer == 'timeout':
                print('    TIMEOUT  %s:%s' % (file, describe(text, change)), flush=True)
            elif with_changes and answer == 'survived':
                print('             %s:%s' % (file, describe(text, change)))
    return total


if __name__ == '__main__':
    sys.exit(main())
