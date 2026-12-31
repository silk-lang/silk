#!/usr/bin/env python3
"""Ask a compiler about the programs that were written to break the borrow checker, and compare with the last answers.

    tools/verify/corpus.py path/to/silk             the 3,600 programs that were also run, about a minute
    tools/verify/corpus.py path/to/silk --all       all 16,652, about two minutes
    tools/verify/corpus.py path/to/silk --unpack DIR    only write the programs to DIR
    tools/verify/corpus.py path/to/silk --all --write   store the new answers in corpus.tar.xz

The archive holds the programs and expected.tsv with three columns: the program, `ok` or the error codes, and
  leaked    an older compiler accepted it, and it uses freed memory, as seen by valgrind, or a variable of a block that
            has ended, which valgrind does not see: it must stay refused
  clean     correct: accepted once, and it ran clean under valgrind
  hole      accepted, and it uses freed memory: a known gap. `--write` makes it `leaked` once it is refused
  (empty)   only the answer of the compiler is known
BUG is a `leaked` program that is accepted. CHECK is a `clean` program that is refused now: correct code is lost,
unless you can say why the program is wrong. Any other line needs a look; build the program and run it under valgrind.
Exit status 1 after a BUG. Only the front end runs, so a program that is `ok` here can still fail in a build.
"""
import argparse, collections, concurrent.futures, os, tarfile
import common

ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
ap.add_argument('silk')
ap.add_argument('--all', action='store_true', help='also the programs that were never run')
ap.add_argument('--write', action='store_true', help='store the answers of this run')
ap.add_argument('--unpack', metavar='DIR')
ap.add_argument('-j', '--jobs', type=int, default=os.cpu_count())
args = ap.parse_args()

ARCHIVE = os.path.join(common.HERE, 'corpus.tar.xz')
folder = os.path.abspath(args.unpack or common.TEMP)
with tarfile.open(ARCHIVE) as archive:
    archive.extractall(folder, filter='data')
folder = os.path.join(folder, 'corpus')
if args.unpack:
    print(folder)
    raise SystemExit
table_path = os.path.join(folder, 'expected.tsv')
table = [line.rstrip('\n').split('\t') for line in open(table_path)]
rows = table if args.all else [row for row in table if row[2]]
silk = os.path.abspath(args.silk)


def ask(row):
    path = os.path.join(folder, 'programs', row[0])
    r = common.start([silk, '--stdlib', common.STDLIB, '--root', os.path.dirname(path),
                      '--cache-dir', os.path.join(common.TEMP, 'cache'), '-fsyntax-only', path])
    if r.code == common.HANG:
        return 'HANG'
    codes = common.codes(r.text)
    return ' '.join(codes) if codes else 'ok' if r.code == 0 else 'CRASH'


def plain(entry):
    """The same programs make the same archive, whoever packs them."""
    entry.uid = entry.gid = entry.mtime = 0
    entry.uname = entry.gname = ''
    return entry


with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
    answers = list(pool.map(ask, rows))

count = collections.Counter()
for row, answer in zip(rows, answers):
    if answer == row[1]:
        continue
    count['changed'] += 1
    kind = 'BUG' if row[2] == 'leaked' and answer == 'ok' else 'CHECK' if row[2] == 'clean' else ''
    count[kind] += 1
    print(f'{kind:6}{row[0]}: {row[1]} -> {answer}  {row[2]}')
    if args.write:
        row[1] = answer
        if row[2] == 'hole' and answer not in ('ok', 'CRASH', 'HANG'):
            row[2] = 'leaked'
print(f"{len(rows)} programs: {count['changed']} changed, {count['BUG']} leaks accepted, "
      f"{count['CHECK']} correct programs refused")

if args.write:
    with open(table_path, 'w') as out:
        out.writelines('\t'.join(row) + '\n' for row in table)
    with tarfile.open(ARCHIVE + '.new', 'w:xz') as archive:
        archive.add(folder, 'corpus', filter=plain)
    os.replace(ARCHIVE + '.new', ARCHIVE)
raise SystemExit(count['BUG'] > 0)
