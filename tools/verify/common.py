"""What the tools of this folder share: the compiler under test, `silk verify`, builds, runs."""
import atexit, collections, os, re, shutil, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
STDLIB = os.environ.get('STDLIB') or os.path.join(REPO, 'stdlib')
TEMP = tempfile.mkdtemp(prefix='silk-verify-')
atexit.register(shutil.rmtree, TEMP, True)
ENV = dict(os.environ, SILK_HOME=os.path.join(TEMP, 'home'))

Result = collections.namedtuple('Result', 'code text')
HANG = 'HANG'  # `code` of a program that did not end in time


def start(command, timeout=60, **more):
    try:
        r = subprocess.run(command, capture_output=True, text=True, errors='replace', timeout=timeout, env=ENV, **more)
    except subprocess.TimeoutExpired as late:
        return Result(HANG, str(late))
    return Result(r.returncode, r.stdout + r.stderr)


def crashed(result):
    """Whether the compiler itself failed: a signal, or a panic (134)."""
    return result.code == HANG or result.code < 0 or result.code >= 128


def codes(text):
    return sorted(set(re.findall(r'error\[(\w+)', text)))


def verify(silk, path, *options, root=None, stdlib=None, timeout=60):
    """Runs `silk verify` without the cache. `outcomes(result.text)` reads what it says about each contract."""
    return start([silk, 'verify', '--stdlib', stdlib or STDLIB, '--root', root or os.path.dirname(os.path.abspath(path)),
                  '--no-cache', '--timings', *options, path], timeout)


def outcomes(text):
    """[(outcome, contract)] of a run with `--timings`."""
    return re.findall(r'ms\s+(?:cached\s+)?(proved|partial|conditional|unknown|failed|not checked)\s+`([^`]*)`', text)


def build(silk, path, exe, *options, root=None, timeout=120):
    return start([silk, '--stdlib', STDLIB, '--root', root or os.path.dirname(os.path.abspath(path)), '--no-cache',
                  *options, '-o', exe, path], timeout)


def memcheck(exe, timeout=60):
    """Runs a program under valgrind: ('hole', first message) when it reads or writes freed or foreign memory."""
    r = start(['valgrind', '-q', '--error-exitcode=99', exe], timeout)
    if r.code == HANG:
        return 'hangs', ''
    if '==' in r.text and re.search(r'Invalid (read|write)|uninitialised|Invalid free', r.text):
        return 'hole', next(l for l in r.text.split('\n') if '==' in l)
    return 'runs %d' % r.code, r.text


def z3():
    """The Python package of Z3."""
    try:
        import z3 as package
    except ImportError:
        if {'-h', '--help'} & set(sys.argv):
            return None
        sys.exit('This tool needs Z3: python3 -m pip install z3-solver')
    return package
