"""Random edits of a small project, proved with a kept cache and without one. Part of `fuzz_programs.py`.

Each file has a few versions that change a body, a contract, a constant, an implementation or a possible target of a
call. Compare ordinary reports and, on other edits, the outcome of each goal including the implementation.
The latter bypasses the whole-report cache while still exercising individual proof hits.
"""
import os
import re

import common

FILES = {
    'util.silk': ['''pub fn inc(x: u32) -> u32 { return x + 1 }
pub fn half(x: u32) -> u32 { return x / 2 }
''', '''pub fn inc(x: u32) -> u32 { return x + 2 }
pub fn half(x: u32) -> u32 { return x / 2 }
''', '''// Moved.
pub fn half(x: u32) -> u32 { return x / 2 }
pub fn inc(x: u32) -> u32 { return 1 + x }
''', '''pub fn inc(x: u32) -> u32 { return x + 1 }
pub fn half(x: u32) -> u32 requires { x != 0 } ensures { true } { return x / 2 }
''', '''pub fn inc(x: u32) -> u32 { return x + 1 }
pub fn half(x: u32) -> u32 {
  while (x == 7) {}
  return x / 2
}
''', '''pub fn inc(x: u32) -> u32 { static if (Build.cfg("two")) { return x + 2 } else { return x + 1 } }
pub fn half(x: u32) -> u32 { return x / 2 }
'''],
    'shape.silk': ['''pub interface Shape { fn area(self: &Self) -> u32%s }
pub struct A { pub n: u32 }
impl Shape for A { fn area(self: &Self) -> u32 { return %d } }
''' % version for version in [(' ensures { result < 9 }', 8), (' ensures { result < 9 }', 9),
                              (' ensures { result < 10 }', 9), ('', 8)]],
    'more.silk': ['''import shape { Shape }
pub struct B { pub n: u32 }
impl Shape for B { fn area(self: &Self) -> u32 {%s return self.n & %d } }
pub const T: [2]u32 = { 1, %d }
''' % version for version in [('', 7, 2), ('', 15, 2), (' while (self.n == 3) {}\n ', 7, 2), ('', 7, 3)]] + [
        'pub struct B { pub n: u32 }\npub const T: [2]u32 = { 1, 2 }\n'],
    'generic.silk': ['pub fn max<X>(a: X, b: X) -> X%s { return a %s b ? a : b }\n' % version for version in [
        (' ensures { result >= a && result >= b }', '>'), (' ensures { result >= a }', '>'), ('', '>'),
        (' ensures { result >= a && result >= b }', '<')]],
    'main.silk': ['''import util
import shape { Shape, A }
import more { B, T }
import generic { max }
fn next(x: u32) -> u32 requires { x < 9 } ensures { result == x + 1 } { return util.inc(x) }
fn area(s: &dyn Shape) -> u32 ensures { result < 9 } { return s.area() }
fn entry(i: usize) -> u32 requires { i < 2 } ensures { result <= 2 } { return T[i] }
fn larger(x: u8, y: u8) -> u8 ensures { result >= y } { return max<u8>(x, y) }
fn call(p: *fn(u32) -> u32) -> u32 ensures { true } { return p(1) }
fn main() -> i32 { return @cast<i32>(next(2) + call(util.half)) }
''']}
OPTIONS = [[], [], [], ['--cfg', 'two'], ['--filter=area'], ['-O2'], ['--budget', '500']]
EDITS = 20


class Cache:
    name = 'cache'

    def run(self, batch, rng):
        used = dict.fromkeys(FILES, 0)
        for name, versions in FILES.items():
            batch.write(name[:-5], versions[0])
        for edit in range(EDITS):
            for name in rng.sample(list(FILES), rng.choice([0, 1, 1, 2])):
                used[name] = rng.randrange(len(FILES[name]))
                batch.write(name[:-5], FILES[name][used[name]])
            options = rng.choice(OPTIONS)
            if edit % 4 >= 2:
                options = options + ['--timings']
            kept = self.answer(batch, options + ['--cache-dir', os.path.join(batch.folder, 'cache')])
            fresh = self.answer(batch, options + ['--no-cache'])
            if common.crashed(kept) or common.crashed(fresh):
                what = 'COMPILER CRASH'
            elif kept != fresh:
                what = 'CACHE DIFFERS'
            elif not self.complete(fresh, used, options):
                what = 'CONTRACT REFUSED'
            else:
                batch.counts['answers compared'] += 1
                batch.counts['exit %s' % fresh.code] += 1
                continue
            program = ''.join('// %s\n%s' % (name, FILES[name][version]) for name, version in used.items())
            program = '/* With the cache, exit %s:\n%s\nWithout, exit %s:\n%s*/\n%s' % (*kept, *fresh, program)
            batch.find(what, 'edit %d, exit %s with the cache and %s without, options %s' % (
                edit + 1, kept.code, fresh.code, ' '.join(options) or 'none'), program)
            break

    def complete(self, result, used, options):
        # Identical errors, or skipping the same goal twice, do not count as a comparison.
        expected = ['`main.area`']
        if 'ensures' in FILES['shape.silk'][used['shape.silk']]:
            expected.append('`shape.Shape.area` as implemented by `shape.A.area`')
            if 'impl Shape' in FILES['more.silk'][used['more.silk']]:
                expected.append('`shape.Shape.area` as implemented by `more.B.area`')
        if '--filter=area' not in options:
            expected.extend(['`main.next`', '`main.entry`', '`main.larger`', '`main.call`'])
            if 'ensures' in FILES['generic.silk'][used['generic.silk']]:
                expected.append('`generic.max<u8>`')
            if 'ensures' in FILES['util.silk'][used['util.silk']]:
                expected.append('`util.half`')
        if result.code not in (0, 1, 3) or not re.search(r'(?m)^%d contracts?: ' % len(expected), result.text):
            return False
        if '--timings' not in options:
            return True
        actual = re.findall(r'(?m)^(?:proved|partial|conditional|unknown|failed)\s+(`.*`)$', result.text)
        return sorted(actual) == sorted(expected)

    def answer(self, batch, options):
        result = common.start([batch.silk, 'verify', '--stdlib', common.STDLIB, '--root', batch.folder, '-j', '1',
                               *options, os.path.join(batch.folder, 'main.silk')], 120)
        text = re.sub(r' \((no change, )?[\d.]+ m?s\)', '', result.text)
        if '--timings' in options:
            text = re.sub(r'(?m)^[\d.]+ ms +(?:cached +)?', '', text)
            text = re.sub(r'(?m)^\d+ of \d+ modules parsed, \d+ functions lowered\n', '', text)
            text = re.sub(r'(?m)^\d+ SAT refutations checked, 0 rejected this run\n', '', text)
        return common.Result(result.code, text)
