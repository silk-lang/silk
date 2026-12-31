#!/usr/bin/env python3
"""Run the Silk verifier checks for one event. See docs/verification-validation.md.

Run at the checkout root with a compiler built from that checkout, for example
    python3 tools/verify/campaign.py build/direct/silk --profile nightly --seed 512
A successful run means the selected checks ran and met their individual gates.
Open gaps, partial contracts and surviving mutations remain visible for review.
"""
import argparse
import collections
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time
import traceback

import common
import finite


def revision():
    """Identify the checkout even outside GitHub Actions or in a source archive."""
    try:
        head = subprocess.check_output(['git', 'rev-parse', 'HEAD'], text=True, stderr=subprocess.DEVNULL).strip()
        changes = subprocess.check_output(['git', 'status', '--porcelain', '--', 'compiler/src', 'stdlib', 'tools/verify'])
        return head + ('-dirty' if changes else '')
    except (OSError, subprocess.CalledProcessError):
        return os.getenv('GITHUB_SHA')


class Campaign:
    def __init__(self, options):
        self.out = options.out
        self.silk = str(options.silk.resolve())
        with open(self.silk, 'rb') as binary:
            digest = hashlib.file_digest(binary, 'sha256').hexdigest()
        self.report = dict(profile=options.profile, seed=options.seed, compiler=self.silk,
                           revision=revision(), compiler_sha256=digest, checks=[])
        self.checks = self.report['checks']

    def save(self, complete=False):
        self.report['complete'] = complete
        self.report['passed'] = complete and all(item['passed'] for item in self.checks)
        (self.out / 'report.json').write_text(json.dumps(self.report, indent=2) + '\n')
        lines = [f"### Silk verification · {self.report['profile']} · seed {self.report['seed']}", '',
                 f"Checkout `{self.report['revision'] or 'unavailable'}` · Compiler SHA-256 `{self.report['compiler_sha256']}`", '',
                 '| Check | Gate | Seconds | Evidence |', '|---|---|---:|---|']
        for row in self.checks:
            result = 'Pass' if row['passed'] else '**Fail**'
            evidence = row['summary'].replace('|', '\\|').replace('\n', ' ')
            lines.append(f"| {row['name']} | {result} | {row['seconds']} | {evidence} |")
        if not complete:
            lines.extend(['', '**Incomplete campaign.**'])
        lines.extend(['', 'The artifact contains the generated probe, full logs and commands. '
                      'Inspect partial proofs, open gaps and surviving mutations separately.'])
        (self.out / 'summary.md').write_text('\n'.join(lines) + '\n')

    def run(self, name, command, summarize=None, timeout=600):
        """Keep the evidence on failures, and continue with independent checks."""
        print(f'Running {name}', flush=True)
        start = time.monotonic()
        log = self.out / (name + '.log')
        record = dict(name=name, passed=False, log=log.name, command=command)
        try:
            if command is None:
                summary = finite.check(self.silk, self.out, self.report['profile'] == 'weekly')
                if self.report['profile'] == 'weekly':
                    summary += f', {len(finite.FAULTS)} injected faults caught'
                log.write_text(summary + '\n')
            else:
                with log.open('w') as output:
                    code = subprocess.run(command, env=common.ENV, stdout=output, stderr=subprocess.STDOUT,
                                          timeout=timeout).returncode
                record['exit'] = code
                text = log.read_text(errors='replace')
                if code:
                    print(text[-2500:])
                    reason = re.search(r'^\d+ SAT refutations checked, [1-9]\d* rejected this run$', text, re.M)
                    raise ValueError(reason[0] if reason else f'exit {code}')
                if name == 'mutate':
                    timed_out = re.search(r'^\d+ functions in \d+ files: .*, [1-9]\d* timeouts.*$', text, re.M)
                    if timed_out:
                        raise ValueError(timed_out[0])
                summary = ' '.join(summarize(text).split())
            record.update(passed=True, summary=summary)
        except (OSError, ValueError, subprocess.TimeoutExpired) as error:
            with log.open('a') as output:
                traceback.print_exc(file=output)
            record['summary'] = f'{str(error)[:240]} (see {log.name})'
        record['seconds'] = round(time.monotonic() - start, 2)
        print(record['summary'], flush=True)
        self.checks.append(record)
        self.save()

    def tool(self, name, pattern, *args, timeout=600):
        command = [sys.executable, f'tools/verify/{name}.py', self.silk, *map(str, args)]
        required = pattern if isinstance(pattern, tuple) else (pattern,)
        self.run(name, command, lambda text: ' · '.join(measured(text, p) for p in required), timeout)


def measured(text, pattern):
    """Fail closed if a tool stopped testing anything or its evidence format changed."""
    for line in reversed(text.splitlines()):
        if re.search(pattern, line):
            return line
    raise ValueError('no nonempty measurement')


def proofs(text):
    counts = collections.Counter(outcome for outcome, _ in common.outcomes(text))
    summary = measured(text, r'^[1-9]\d* contracts?:')
    total = sum(map(int, re.findall(r'(\d+) (?:contracts?|more they rely on):', summary)))
    if counts.total() != total or set(counts) - {'proved', 'partial'}:
        raise ValueError(f'unresolved or incomplete proof set: {counts} of {total}')
    certificates = measured(text, r'^\d+ SAT refutations checked, \d+ rejected this run$')
    if not certificates.endswith(', 0 rejected this run'):
        raise ValueError(certificates)
    return f'{summary} · {certificates}'


def run(options):
    job = Campaign(options)
    job.save()
    print(f'Reports in {job.out}', flush=True)
    job.run('finite', None)
    if options.profile == 'pr':
        job.run('regressions', [job.silk, 'test', '--no-cache', '--stdlib', 'stdlib', '--root', 'compiler/src',
                                'compiler/src/lang/verify/mod.silk', '--filter', 'lang.verify'],
                lambda text: measured(text, r'Tests\s+[1-9]\d* passed, 0 failed, 0 skipped'))
    if options.profile == 'release':
        for target in ['x86_64-unknown-linux-gnu', 'aarch64-apple-darwin']:
            for root, entry, flags in [('stdlib', 'tests.silk', []),
                                       ('compiler/src', 'main.silk', ['--budget', '30000000'])]:
                job.run(target + '-' + root.split('/')[0],
                        [job.silk, 'verify', '--no-cache', '--timings', '--target', target,
                         '--stdlib', 'stdlib', '--root', root, *flags, root + '/' + entry], proofs)
    if options.profile in ('nightly', 'weekly'):
        controls = ['--faults'] if options.profile == 'weekly' else []
        job.tool('check_translation', r'^check_translation: [1-9]\d* contracts, 65536 inputs each, [1-9]\d* violating rows, '
                 + ('5' if controls else '0') + ' injected faults caught$', '--out', job.out / 'translation', *controls)
        arguments = ['--seconds', options.seconds, '--seed', options.seed, '--jobs', options.jobs]
        measurements = {
            'fuzz_programs': (r'^fuzz_programs.*\b[1-9]\d* contracts', r'^cache .*\b[1-9]\d* answers compared'),
            'fuzz_solver': r'^fuzz_solver.*\b[1-9]\d* contracts',
            'check_rules': r'^check_rules.*\b[1-9]\d* right',
        }
        for tool, required in measurements.items():
            extra = ['--open', job.out / 'solver-open.tsv'] if tool == 'fuzz_solver' else []
            job.tool(tool, required, *arguments, '--out', job.out / tool, *extra, timeout=options.seconds + 600)
    if options.profile == 'weekly':
        job.tool('compare_z3', r'^compare_z3.*\b[1-9]\d* questions', '--compiler', '--jobs', options.jobs,
                 '--out', job.out / 'compare_z3', timeout=1200)
        job.tool('gaps', r'^[1-9]\d* questions, 0 broken', '--verify-only', '-j', options.jobs)
        job.tool('coverage', (r'^stdlib: .* [1-9]\d* functions', r'^compiler/src: .* [1-9]\d* functions'))
        job.tool('mutate', r'^\d+ functions in \d+ files: [1-9]\d* changes, .*?, 0 timeouts',
                 '--all', '--max', 2, '--seed', options.seed, '--jobs', options.jobs, '--list', timeout=1200)
    job.save(complete=True)
    return 0 if job.report['passed'] else 1


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('silk', type=Path)
    parser.add_argument('--profile', choices=['pr', 'release', 'nightly', 'weekly'], default='pr')
    parser.add_argument('--out', type=Path, help='new or empty report directory, default a fresh one below build/')
    parser.add_argument('--seed', type=int, default=1)
    parser.add_argument('--seconds', type=int, default=60, help='work time per randomized tool')
    parser.add_argument('--jobs', type=int, default=min(4, os.cpu_count() or 1))
    options = parser.parse_args()
    if Path.cwd() != Path(common.REPO) or not options.silk.is_file() or not os.access(options.silk, os.X_OK):
        parser.error('run in the checkout root with a working compiler from this revision')
    if min(options.seconds, options.jobs) < 1:
        parser.error('seconds and jobs must be positive')
    if options.out is None:
        Path('build').mkdir(exist_ok=True)
        options.out = Path(tempfile.mkdtemp(dir='build', prefix='verification-'))
    else:
        options.out.mkdir(parents=True, exist_ok=True)
        if any(options.out.iterdir()):
            parser.error('use a fresh --out directory to avoid mixing results')
    return run(options)


if __name__ == '__main__':
    sys.exit(main())
