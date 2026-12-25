#!/usr/bin/env python3
"""Compare `silk rustc` with rustc on rustc's own tests/ui programs.

rustc is the reference: every program that a stable compiler can be asked to build goes through both
compilers, and the two outcomes are compared at four depths:

  accept   both accept or both reject the program
  codes    the same set of error codes
  lines    the same error codes on the same lines
  run      for programs that run: the same exit status, stdout and, unless --loose, stderr

Get the programs from the source release that matches the rustc in use, for example
https://static.rust-lang.org/dist/rustc-1.100.0-src.tar.xz (only tests/ui is needed), then:

  tools/rust-ui-suite.py --ui DIR/tests/ui --silk build/release/silk --jobs 4 [PATTERN...]

A PATTERN is a path prefix or a glob relative to tests/ui. What rustc does is kept in --state and
reused; what silk does is run again each time. --list KIND prints the programs of one kind, --show
prints both sides of each program that differs, and --save/--against compare two runs.

Programs that need a nightly compiler (#![feature], -Z), another architecture or parts of rustc's own
build are left out, and the summary says how many.
"""
import argparse, collections, concurrent.futures, fnmatch, json, os, re, resource, shutil, signal, subprocess, sys, tempfile
from pathlib import Path

DIRECTIVE = re.compile(r'^\s*//@\s*(?:\[([^\]]+)\]\s*)?([a-zA-Z0-9_-]+)\s*(?::\s*(.*?))?\s*$')
MODES = {'run-pass', 'run-fail', 'run-crash', 'run-fail-or-crash', 'check-pass', 'build-pass', 'check-fail', 'build-fail'}
OTHER_ONLY = re.compile(r'^only-(?!x86_64$|x86_64-unknown-linux-gnu$|linux$|gnu$|unix$|64bit$|elf$|stable$|x86_64-or)')
IGNORED = {'ignore-x86_64', 'ignore-linux', 'ignore-gnu', 'ignore-x86_64-unknown-linux-gnu', 'ignore-64bit', 'ignore-test',
           'ignore-stable', 'ignore-auxiliary', 'ignore-elf', 'ignore-unix'}
NEEDS = {'needs-sanitizer-support', 'needs-sanitizer-address', 'needs-sanitizer-cfi', 'needs-sanitizer-kcfi',
         'needs-sanitizer-memory', 'needs-sanitizer-thread', 'needs-sanitizer-leak', 'needs-sanitizer-hwaddress',
         'needs-llvm-components', 'needs-llvm-zstd', 'needs-enzyme', 'needs-offload', 'needs-rust-lld', 'needs-xray',
         'needs-profiler-runtime', 'needs-git-hash', 'needs-dlltool', 'needs-force-clang-based-tests', 'needs-matching-clang',
         'needs-relocation-model-pic', 'needs-wasmtime', 'needs-target-std', 'needs-rustc-debug-assertions',
         'needs-std-debug-assertions', 'min-llvm-version', 'add-minicore', 'add-core-stubs', 'incremental'}
TOOL_TIMEOUT, RUN_TIMEOUT = 30, 10


class Case:
    def __init__(self, ui, path, rev):
        self.ui, self.path, self.rev = ui, path, rev
        self.name = path + (f'#{rev}' if rev else '')
        self.mode, self.flags, self.edition = 'check-fail', [], None
        self.aux, self.crates, self.macros = [], [], []
        self.run_env, self.unset, self.tool_env, self.run_flags = {}, [], {}, []
        self.skip = None


def directives(text, rev):
    for line in text.split('\n'):
        m = DIRECTIVE.match(line)
        if m and (m.group(1) is None or rev in [r.strip() for r in m.group(1).split(',')]):
            yield m.group(2), (m.group(3) or '').strip()


def words(s):
    import shlex
    try: return shlex.split(s)
    except ValueError: return s.split()


def newest_edition(value):
    # `2018..` and `2018..2024` name a range; compiletest takes its first edition.
    return value.split('..')[0].lstrip('=') or '2015'


def load(ui, path):
    text = (ui / path).read_bytes().decode('utf-8', 'replace')
    revs = []
    for key, val in directives(text, None):
        if key == 'revisions': revs = val.split()
    cases = []
    for rev in revs or [None]:
        c = Case(ui, path, rev)
        for key, val in directives(text, rev):
            if key in MODES: c.mode = key
            elif key == 'compile-flags': c.flags += words(val)
            elif key == 'edition': c.edition = newest_edition(val)
            elif key == 'aux-build': c.aux.append(val)
            elif key == 'aux-crate':
                name, _, file = val.partition('=')
                c.crates.append((name.split(':')[-1], file))
            elif key == 'proc-macro': c.macros.append(val)
            elif key == 'aux-bin' or key == 'aux-codegen-backend': c.skip = 'auxiliary program'
            elif key == 'exec-env' or key == 'rustc-env':
                k, _, v = val.partition('=')
                (c.run_env if key == 'exec-env' else c.tool_env)[k] = v
            elif key == 'unset-exec-env': c.unset.append(val)
            elif key == 'run-flags': c.run_flags += words(val)
            elif key == 'known-bug': c.skip = 'known bug of rustc'
            elif OTHER_ONLY.match(key): c.skip = 'another target'
            elif key in IGNORED: c.skip = 'ignored on this target'
            elif key in NEEDS: c.skip = "part of rustc's build"
        if re.search(r'#!\[(?:cfg_attr\([^\n]*)?\s*feature\s*\(', text) or any(f.startswith('-Z') for f in c.flags):
            c.skip = c.skip or 'nightly'
        if '--target' in ' '.join(c.flags): c.skip = c.skip or 'another target'
        if 'fake-test-src-base' in text or '$SRC_DIR' in text or 'rustc_private' in text or 'internal_features' in text:
            c.skip = c.skip or "part of rustc's build"
        cases.append(c)
    return cases


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (6 << 30, 6 << 30))
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    os.setsid()


def execute(cmd, cwd, env, timeout):
    """(exit status, stdout, stderr); a timeout has the status 'timeout'."""
    p = subprocess.Popen(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                         preexec_fn=limits)
    try:
        out, err = p.communicate(timeout=timeout)
        return p.returncode, out[:1 << 20].decode('utf-8', 'replace'), err[:1 << 20].decode('utf-8', 'replace')
    except subprocess.TimeoutExpired:
        os.killpg(p.pid, signal.SIGKILL)
        p.communicate()
        return 'timeout', '', ''


HUMAN = re.compile(r'^(error|warning)(?:\[(E\d{4})\])?: (.*)$')
PLACE = re.compile(r'^\s*--> (.*?):(\d+):(\d+)')


def parse_human(text):
    found, cur = [], None
    for line in text.split('\n'):
        m = HUMAN.match(line)
        if m:
            cur = {'level': m.group(1), 'code': m.group(2), 'line': 0, 'file': '', 'msg': m.group(3)}
            found.append(cur)
            continue
        m = PLACE.match(line)
        if m and cur is not None and cur['line'] == 0:
            cur['file'], cur['line'] = os.path.basename(m.group(1)), int(m.group(2))
    return found


def parse_json(text):
    found = []
    for line in text.split('\n'):
        if not line.startswith('{'): continue
        try: d = json.loads(line)
        except ValueError: continue
        if d.get('level') not in ('error', 'warning', 'error: internal compiler error'): continue
        span = next((s for s in d.get('spans', []) if s.get('is_primary')), None)
        # A place inside a macro counts where the program calls the macro.
        while span and span.get('expansion') and span['file_name'].startswith('/rustc/'): span = span['expansion']['span']
        code = (d.get('code') or {}).get('code')
        found.append({'level': d['level'][:7].rstrip(':'), 'code': code if code and re.match(r'E\d{4}$', code) else None,
                      'line': span['line_start'] if span else 0, 'file': os.path.basename(span['file_name']) if span else '',
                      'msg': d['message']})
    return found


NOISE = re.compile(r'^(aborting due to|\d+ warnings? emitted|could not compile|process didn)')


class Tool:
    def __init__(self, kind, exe, extra, cache):
        self.kind, self.exe, self.extra, self.cache = kind, exe, extra, cache

    def base(self):
        if self.kind == 'rustc': return [self.exe]
        return [self.exe, 'rustc'] + self.extra

    def env(self, case):
        env = {k: v for k, v in os.environ.items() if not k.startswith(('RUST', 'CARGO'))}
        env.update(case.tool_env)
        if self.kind == 'silk':
            env['SILK_RUST_CACHE_DIR'] = self.cache
            env['SILK_NO_LLVM_DAEMON'] = '1'
        return env

    def build_aux(self, case, file, tmp, macro, done):
        """Builds one auxiliary crate and those it names; gives its path or an error."""
        if file in done: return done[file]
        done[file] = (None, 'auxiliary crates in a circle')
        src = (case.ui / case.path).parent / 'auxiliary' / file
        if not src.exists(): src = (case.ui / case.path).parent / file
        if not src.exists():
            done[file] = (None, 'no such auxiliary crate')
            return done[file]
        text = src.read_bytes().decode('utf-8', 'replace')
        flags, edition, externs = [], None, []
        for key, val in directives(text, case.rev):
            if key == 'compile-flags': flags += words(val)
            elif key == 'edition': edition = newest_edition(val)
            elif key in ('aux-build', 'proc-macro'): self.build_aux(case, val, tmp, key == 'proc-macro', done)
            elif key == 'aux-crate':
                name, _, dep = val.partition('=')
                got = self.build_aux(case, dep, tmp, False, done)
                if got[0]: externs += ['--extern', f'{name.split(":")[-1]}={got[0]}']
        name = src.stem.replace('-', '_')
        kind = re.search(r'#!\[crate_type\s*=\s*"([^"]+)"', text)
        kind = 'proc-macro' if macro else (kind.group(1) if kind else 'rlib')
        if kind in ('lib', 'dylib'): kind = 'rlib'
        named = re.search(r'#!\[crate_name\s*=\s*"([^"]+)"', text)
        cname = named.group(1) if named else name
        out = f'{tmp}/lib{cname}.so' if kind == 'proc-macro' else f'{tmp}/lib{cname}.rlib'
        cmd = self.base() + [str(src), '--crate-type', kind, '-L', tmp, '-o', out, '-A', 'warnings'] + externs + flags
        if not named: cmd += ['--crate-name', name]
        if edition: cmd += ['--edition', edition]
        if case.rev: cmd += ['--cfg', case.rev]
        if kind == 'proc-macro': cmd += ['--extern', 'proc_macro']
        code, _, err = execute(cmd, tmp, self.env(case), TOOL_TIMEOUT)
        if code != 0:
            first = next((l for l in err.split('\n') if l.startswith('error')), f'status {code}')
            done[file] = (None, f'auxiliary {file}: {first}')
        else:
            done[file] = (out, None)
        return done[file]

    def outcome(self, case):
        tmp = tempfile.mkdtemp(prefix='rust-ui-')
        try:
            return self.outcome_in(case, tmp)
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def outcome_in(self, case, tmp):
        done, cmd = {}, self.base() + [str(case.ui / case.path), '-L', tmp]
        for file in case.aux:
            got = self.build_aux(case, file, tmp, False, done)
            if got[1]: return {'state': 'aux', 'why': got[1], 'diags': []}
        for name, file in case.crates + [(None, f) for f in case.macros]:
            got = self.build_aux(case, file, tmp, name is None, done)
            if got[1]: return {'state': 'aux', 'why': got[1], 'diags': []}
            cmd += ['--extern', f'{name or Path(file).stem.replace("-", "_")}={got[0]}']
        exe = f'{tmp}/a'
        if case.mode.startswith(('run-', 'build-')): cmd += ['-o', exe]
        else: cmd += ['--emit=metadata', '-o', f'{tmp}/a.rmeta']
        if case.edition: cmd += ['--edition', case.edition]
        if case.rev: cmd += ['--cfg', case.rev, '--check-cfg', f'cfg({case.rev})', '--check-cfg', 'cfg(test,FALSE)']
        if case.mode.endswith('pass'): cmd += ['-A', 'unused']
        cmd += case.flags
        if self.kind == 'rustc': cmd += ['--error-format=json']
        code, out, err = execute(cmd, tmp, self.env(case), TOOL_TIMEOUT)
        diags = [d for d in (parse_json(err) if self.kind == 'rustc' else parse_human(err + '\n' + out)) if not NOISE.match(d['msg'])]
        r = {'state': 'ok' if code == 0 else 'error', 'diags': diags}
        if code == 'timeout': r['state'] = 'timeout'
        elif code not in (0, 1) or (code == 1 and not any(d['level'] == 'error' for d in diags)):
            r['state'], r['why'] = 'crash', f'status {code}: {(err or out).strip()[-300:]}'
        if code == 0 and case.mode.startswith('run-') and os.path.exists(exe):
            env = {k: v for k, v in os.environ.items() if not k.startswith('RUST')}
            env.update(case.run_env)
            for k in case.unset: env.pop(k, None)
            st, so, se = execute([exe] + case.run_flags, tmp, env, RUN_TIMEOUT)
            clean = lambda s: re.sub(r"(thread '[^']*') \(\d+\)", r'\1 (N)', s.replace(tmp, 'TMP'))
            r['run'] = [st, clean(so)[:20000], clean(se)[:20000]]
        return r


def judge(ref, got, loose):
    """The kind of difference, from the worst down, or 'same'."""
    if ref['state'] == 'aux': return 'skip'
    if ref['state'] in ('timeout', 'crash'): return 'skip'
    if got['state'] in ('crash', 'timeout'): return got['state']
    if got['state'] == 'aux': return 'aux'
    if ref['state'] == 'ok' and got['state'] == 'error': return 'rejects'
    if ref['state'] == 'error' and got['state'] == 'ok': return 'accepts'
    if ref['state'] == 'ok':
        if 'run' in ref:
            if 'run' not in got: return 'crash'
            if ref['run'][0] != got['run'][0]: return 'exit'
            if ref['run'][1] != got['run'][1]: return 'output'
            if not loose and ref['run'][2] != got['run'][2]: return 'stderr'
        return 'same'
    errs = lambda r, f: collections.Counter(f(d) for d in r['diags'] if d['level'] == 'error')
    if set(errs(ref, lambda d: d['code'])) != set(errs(got, lambda d: d['code'])): return 'codes'
    place = lambda d: (d['code'], d['file'], d['line'])
    if set(errs(ref, place)) != set(errs(got, place)): return 'lines'
    return 'same'


ORDER = ['crash', 'timeout', 'rejects', 'exit', 'output', 'stderr', 'accepts', 'aux', 'codes', 'lines', 'same']


def brief(r):
    text = [r['state'] + (f" ({r['why']})" if r.get('why') else '')]
    text += [f"  {d['level']}[{d['code'] or '-'}] {d['file']}:{d['line']}: {d['msg'][:160]}" for d in r['diags'] if d['level'] == 'error'][:12]
    if 'run' in r: text.append(f"  exit {r['run'][0]}  stdout {r['run'][1][-300:]!r}  stderr {r['run'][2][-300:]!r}")
    return '\n'.join('    ' + t for t in text)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--ui', type=Path, required=True)
    ap.add_argument('--silk', default=str(Path(__file__).resolve().parent.parent / 'build/release/silk'))
    ap.add_argument('--rustc', default=os.environ.get('RUSTC_EXE', '/opt/cargo/bin/rustc'))
    ap.add_argument('--state', type=Path, default=Path.home() / '.cache/silk-rust-ui')
    ap.add_argument('--flags', default='', help='extra flags for silk, such as "--backend=llvm -O"')
    ap.add_argument('--jobs', type=int, default=os.cpu_count())
    ap.add_argument('--loose', action='store_true', help='do not compare what programs write to stderr')
    ap.add_argument('--list', metavar='KIND')
    ap.add_argument('--show', action='store_true')
    ap.add_argument('--save', type=Path)
    ap.add_argument('--against', type=Path, help='a result of --save; prints what changed')
    ap.add_argument('--from-file', type=Path, help='names of programs, one per line')
    ap.add_argument('--every', type=int, default=1, help='take only each Nth program')
    ap.add_argument('patterns', nargs='*')
    o = ap.parse_args()
    ui = o.ui.resolve()
    o.state.mkdir(parents=True, exist_ok=True)
    version = subprocess.run([o.rustc, '--version'], capture_output=True, text=True).stdout.strip()
    ref_file = o.state / ('ref-' + re.sub(r'\W+', '-', version) + '.jsonl')
    refs = {}
    if ref_file.exists():
        for line in ref_file.open():
            k, v = json.loads(line)
            refs[k] = v

    chosen = None
    if o.from_file: chosen = {l.split()[0] for l in o.from_file.read_text().split('\n') if l.strip()}
    cases, skipped = [], collections.Counter()
    for d, dirs, files in os.walk(ui):
        dirs[:] = sorted(x for x in dirs if x != 'auxiliary')
        for f in sorted(files):
            if not f.endswith('.rs'): continue
            path = os.path.relpath(os.path.join(d, f), ui)
            if chosen is None and o.patterns and not any(path.startswith(p) or fnmatch.fnmatch(path, p) for p in o.patterns): continue
            if chosen is not None and path not in {c.split('#')[0] for c in chosen if c.startswith(path)}: continue
            for c in load(ui, path):
                if chosen is not None and c.name not in chosen and path not in chosen: continue
                if c.skip: skipped[c.skip] += 1
                else: cases.append(c)
    cases = cases[::o.every]

    rustc = Tool('rustc', o.rustc, [], '')
    digest = subprocess.run(['sha256sum', o.silk], capture_output=True, text=True).stdout[:12]
    silk = Tool('silk', os.path.abspath(o.silk), o.flags.split(), str(o.state / f'cache-{digest}'))
    results = {}
    with concurrent.futures.ThreadPoolExecutor(o.jobs) as pool:
        missing = [c for c in cases if c.name not in refs]
        with ref_file.open('a') as out:
            for c, r in zip(missing, pool.map(rustc.outcome, missing)):
                refs[c.name] = r
                out.write(json.dumps([c.name, r]) + '\n')
        if cases: silk.outcome(cases[0])  # makes the standard library once
        for c, r in zip(cases, pool.map(silk.outcome, cases)):
            results[c.name] = (judge(refs[c.name], r, o.loose), r)

    kinds = collections.Counter(k for k, _ in results.values())
    outside = kinds.pop('skip', 0)
    total = sum(kinds.values())
    if o.save: o.save.write_text(json.dumps({n: [k, r] for n, (k, r) in results.items()}))
    if o.against:
        before = json.loads(o.against.read_text())
        for n, (k, _) in sorted(results.items()):
            was = before.get(n, ['new'])[0]
            if was != k and was != 'skip' and k != 'skip':
                print(('worse  ' if was in ORDER and ORDER.index(k) < ORDER.index(was) else 'better ') + f'{n}: {was} -> {k}')
    if o.list or o.show:
        for n, (k, r) in results.items():
            if k in ('same', 'skip') and not o.list or o.list and k != o.list: continue
            print(f'{k:8} {n}')
            if o.show: print('   rustc:\n' + brief(refs[n]) + '\n   silk:\n' + brief(r))
    depth = lambda bad: total - sum(kinds[k] for k in bad)
    wrong = ['crash', 'timeout', 'rejects', 'accepts', 'aux']
    pct = lambda n: f'{n}/{total} ({100 * n / max(total, 1):.1f}%)'
    print('  '.join(f'{k}={kinds[k]}' for k in ORDER if kinds[k]))
    print(f'accept {pct(depth(wrong))}   codes {pct(depth(wrong + ["codes", "exit", "output", "stderr"]))}   all {pct(kinds["same"])}')
    print('left out: ' + ', '.join(f'{v} {k}' for k, v in skipped.most_common()) + (f', {outside} that rustc cannot build here' if outside else ''))


if __name__ == '__main__':
    sys.exit(main())
