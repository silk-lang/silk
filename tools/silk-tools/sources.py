"""Content-checked Git snapshots shared by package imports and silk x."""
import contextlib
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import subprocess
import tempfile
import tomllib

HOME = Path(os.path.normpath(os.environ.get("SILK_HOME", Path.home() / ".silk")))
REV = re.compile(r"(?:[0-9a-f]{40}|[0-9a-f]{64})")
VERSION = re.compile(r"[0-9][0-9A-Za-z.+-]{0,191}")
NAME = re.compile(r"[A-Za-z0-9_][A-Za-z0-9_.-]*")
MAX_BYTES = 256 << 20


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def relative(value, root=False):
    require(isinstance(value, str), "expected a relative path")
    if root and value == ".":
        return value
    parts = value.split("/")
    require(all(p not in ("", ".", "..", ".git") and "\\" not in p and p.isprintable()
                for p in parts), f"unsafe relative path {value!r}")
    return value


def key(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def read(path, default=None):
    if not path.exists():
        return default
    require(path.is_file() and not path.is_symlink(), f"invalid metadata file {path}")
    return json.loads(path.read_bytes())


def atomic(path, value, binary=False):
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(value if binary else (json.dumps(value, indent=2, sort_keys=True) + "\n").encode())
    os.replace(tmp.name, path)


@contextlib.contextmanager
def serial(path):
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a") as handle:
        fcntl.flock(handle, fcntl.LOCK_EX)
        yield


def manifest(root):
    file = root / "silk.toml"
    return tomllib.loads(file.read_text()) if file.exists() else {}


def github(repo):
    parts = repo.removesuffix(".git").split("/")
    require(len(parts) == 2 and all(NAME.fullmatch(x) for x in parts), "expected github:owner/repo")
    return "https://github.com/" + "/".join(parts).lower() + ".git"


def git(cwd, *args, local=False, limit=8 << 20):
    env = dict(PATH="/usr/bin:/bin", HOME="/nonexistent", GIT_CONFIG_NOSYSTEM="1",
               GIT_CONFIG_GLOBAL="/dev/null", GIT_ALLOW_PROTOCOL="file" if local else "https",
               GIT_TERMINAL_PROMPT="0", GIT_NO_REPLACE_OBJECTS="1")
    for name in ("https_proxy", "HTTPS_PROXY", "NO_PROXY", "no_proxy"):
        if name in os.environ:
            env[name] = os.environ[name]
    if "SSL_CERT_FILE" in os.environ:
        env["GIT_SSL_CAINFO"] = os.environ["SSL_CERT_FILE"]
    cmd = ["/usr/bin/git", "-c", "core.hooksPath=/dev/null", "-c", "http.followRedirects=false",
           "-c", "fetch.fsckObjects=true", "-c", "protocol.version=2",
           "-c", "fetch.unpackLimit=1", "-c", "index.maxInputSize=268435456", *args]
    with tempfile.TemporaryFile() as out:
        status = subprocess.run(cmd, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=out,
                                stderr=subprocess.DEVNULL, timeout=90)
        require(not status.returncode, f"Git {args[0]} failed, check origin and revision")
        require(out.tell() <= limit, "Git response too large")
        out.seek(0)
        return out.read()


def choose(exe, spec, versions):
    require(versions and sum(map(len, versions)) < 100000, "empty or oversized tag set")
    result = subprocess.run([exe, "--select-version", spec, *versions], stdout=subprocess.PIPE, timeout=15)
    require(result.returncode != 3, "ambiguous version, specify an immutable commit")
    require(result.returncode == 0, f"no release satisfies {spec!r}")
    return result.stdout.decode().strip()


def tags(exe, url, local, subdir, spec, rejected):
    prefix = "refs/tags/" + ("" if subdir == "." else subdir + "/") + "v"
    candidates = {}
    with tempfile.TemporaryDirectory() as tmp:
        lines = git(tmp, "ls-remote", "--tags", "--", url, local=local).decode().splitlines()
    for line in lines:
        oid, ref = line.split("\t")
        if not ref.startswith(prefix):
            continue
        version = ref[len(prefix):].removesuffix("^{}")
        if VERSION.fullmatch(version) and REV.fullmatch(oid):
            if ref.endswith("^{}") or version not in candidates:
                candidates[version] = oid
    available = [v for v in candidates if v not in rejected]
    require(available, f"no release satisfies {spec!r} from {url}")
    version = choose(exe, spec, available)
    return version, candidates[version]


def fingerprint(root):
    """Bind path, content, executable mode and membership, including additions."""
    records = []
    size = 0
    require(root.is_dir() and not root.is_symlink(), "invalid source directory")
    def fail(error):
        raise error
    for base, dirs, files in os.walk(root, onerror=fail):
        for name in dirs + files:
            path = Path(base) / name
            info = path.lstat()
            if stat.S_ISDIR(info.st_mode):
                continue
            require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "unsafe source entry")
            size += info.st_size
            require(size <= MAX_BYTES and len(records) < 50000, "snapshot too large")
            records.append((str(path.relative_to(root)), info.st_mode & 0o111,
                            hashlib.sha256(path.read_bytes()).hexdigest()))
    return key(sorted(records))


def populate(url, local, rev, dest):
    # Materialize only regular blobs. No checkout, attributes, archive extraction,
    # hooks, gitlinks, symlinks or filters run on the downloaded repository.
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        git(tmp, "init", "--bare", "--template=", "--object-format=" + ("sha1" if len(rev) == 40 else "sha256"))
        git(tmp, "fetch", "--no-tags", "--depth=1", "--", url, rev, local=local)
        require(git(tmp, "rev-parse", "--verify", "FETCH_HEAD^{commit}").decode().strip() == rev,
                "unexpected Git revision")
        objects = []
        size = 0
        for record in git(tmp, "ls-tree", "-rlz", rev).split(b"\0"):
            if not record:
                continue
            meta, name = record.split(b"\t", 1)
            mode, kind, oid, length = meta.split()
            require(mode in (b"100644", b"100755") and kind == b"blob", "links and submodules are unsupported")
            size += int(length)
            require(size <= MAX_BYTES and len(objects) < 50000, "snapshot too large")
            objects.append((dest / relative(name.decode()), mode, oid, int(length)))
        with tempfile.TemporaryFile() as names, tempfile.TemporaryFile() as blobs:
            names.writelines(oid + b"\n" for _, _, oid, _ in objects)
            names.seek(0)
            subprocess.run(["/usr/bin/git", "cat-file", "--batch"], cwd=tmp, stdin=names, stdout=blobs,
                           env={"GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": "/dev/null"},
                           timeout=60, check=True)
            blobs.seek(0)
            for path, mode, oid, length in objects:
                require(blobs.readline().split() == [oid, b"blob", str(length).encode()], "invalid Git object")
                data = blobs.read(length)
                require(len(data) == length and blobs.read(1) == b"\n", "truncated Git object")
                path.parent.mkdir(parents=True, exist_ok=True)
                with path.open("xb") as file:
                    file.write(data)
                path.chmod(0o500 if mode == b"100755" else 0o400)


def snapshot(url, rev, expected, offline):
    require(REV.fullmatch(rev) and int(rev, 16) != 0, "expected full commit")
    store = HOME / "sources" / "v1"
    identity = key([url, rev])
    path = store / identity
    stamp = store / (identity + ".json")
    with serial(store / (identity + ".lock")):
        if path.exists():
            digest = fingerprint(path)
            require(read(stamp) == digest, "snapshot integrity failed")
        else:
            require(not offline, f"offline and missing {rev}")
            with tempfile.TemporaryDirectory(dir=store) as tmp:
                tree = Path(tmp) / "tree"
                tree.mkdir()
                populate(url, not url.startswith("https://"), rev, tree)
                digest = fingerprint(tree)
                require(not expected or digest == expected, "source differs from lock")
                atomic(stamp, digest)
                tree.rename(path)
        require(not expected or digest == expected, "source differs from lock")
    return path, digest


def resolve(exe, url, spec, subdir, lock, edge, *, offline=False, locked=False, update=False, preview=False, rejected=()):
    require(HOME.is_absolute(), "SILK_HOME must be absolute")
    require(not lock.is_symlink(), "invalid lock path")
    require(not (locked and update), "--locked and --update conflict")
    relative(subdir, root=True)
    url = canonical(url)
    local = not url.startswith("https://")
    require(not local or url.startswith(("/", "file:///")), "invalid Git source")
    if not local:
        require(re.fullmatch(r"https://[a-zA-Z0-9.-]+/[a-zA-Z0-9_./-]+", url), "expected a public HTTPS Git URL")
    with serial(HOME / "locks" / key(str(lock.absolute()))):
        doc = read(lock, {"schema": 1, "sources": {}})
        require(doc["schema"] == 1, "unsupported lock schema")
        records = doc["sources"]
        old = records.get(edge)
        fixed = bool(REV.fullmatch(spec))
        if old and not update:
            require((old["origin"], old["path"], old["selector"]) == (url, subdir, spec),
                    f"stale lock for {edge}, use explicit update")
            version, rev = old["version"], old["rev"]
            require(rev == spec if fixed else choose(exe, spec, [version]) == version, "incorrect lock selection")
            require(re.fullmatch("[a-f0-9]{64}", old["sha256"]), "invalid locked digest")
        else:
            require(not locked, f"missing lock entry for {edge}")
            require(fixed or not offline, "cannot discover tags offline")
            version, rev = ("", spec) if fixed else tags(exe, url, local, subdir, spec, rejected)
            require(not old or old["version"] != version or old["rev"] == rev or fixed,
                    "tag moved, review and pin a full commit")
        path, digest = snapshot(url, rev, old["sha256"] if old and not update else None, offline)
        package = manifest(path / subdir).get("package", {})
        if version:
            require(package.get("version") == version, "Git tag does not match package.version")
        entry = dict(origin=url, selector=spec, path=subdir, rev=rev, sha256=digest,
                     version=version, package=package.get("name", ""))
        if old != entry:
            require(not locked and (not old or update), "locked source metadata mismatch")
            records[edge] = entry
            if not preview:
                atomic(lock, doc)
        return path, entry


def canonical(url):
    if url.startswith("github:"):
        return github(url[7:])
    if url.startswith("https://github.com/"):
        return github(url[19:])
    return url


def trusted_package(project, entry):
    """The user grants unrestricted local compilation to these exact bytes."""
    subject = {"scope": "unrestricted native package", "root": str(project.resolve()), **entry}
    digest = key(subject)
    if not entry["origin"].startswith("https://"):
        path = HOME / "local-sources" / digest
        if read(path) != subject:
            atomic(path, subject)
    elif read(HOME / "trust" / digest) != subject:
        atomic(HOME / "pending" / digest, subject)
        raise ValueError(f'{entry["origin"]}@{entry["rev"]} can use all host resources. '
                         f'After reviewing the source, authorize with silk trust {digest}')
    return digest


def trust(digest):
    require(re.fullmatch(r"[0-9a-f]{64}", digest), "expected a review digest")
    pending = HOME / "pending" / digest
    subject = read(pending)
    require(subject and key(subject) == digest, "unknown review digest")
    require(subject["root"] == str(Path.cwd()), "review requested from a different project")
    print(json.dumps(subject, indent=2))
    atomic(HOME / "trust" / digest, subject)
    pending.unlink()


def verify_package(project, source, digest):
    require(re.fullmatch("[a-f0-9]{64}", digest), "invalid approval digest")
    entry = read(HOME / "trust" / digest) or read(HOME / "local-sources" / digest)
    require(entry and key(entry) == digest and entry["root"] == str(project.resolve()),
            "package trust missing or revoked")
    root, _ = snapshot(entry["origin"], entry["rev"], entry["sha256"], offline=True)
    require(source.is_relative_to(root), "frozen package outside verified checkout")
