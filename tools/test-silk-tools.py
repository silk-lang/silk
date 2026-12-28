"""Offline host integration checks. Run with python3 tools/test-silk-tools.py /path/to/bin/silk.

Requires Python >=3.11, Git, cc, Linux x86-64, bubblewrap with user namespaces
and libseccomp. Exercises the installed binary and the supervisor's OS boundary.
"""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
exe = Path(sys.argv[1]).resolve()
sys.path.insert(0, str(exe.parent / "silk-tools"))
example = Path(__file__).resolve().parents[1] / "examples/tasks_app/tasks.silk"


def run(*args, ok=True, cwd=None):
    result = subprocess.run(args, text=True, capture_output=True, cwd=cwd, timeout=90)
    assert (result.returncode == 0) == ok, (args, result.stdout, result.stderr)
    return result


def resolution(root):
    lib = root / "lib"
    (lib / "src").mkdir(parents=True)
    (lib / "silk.toml").write_text('[package]\nname="codec"\nversion="1.2.0"\n')
    (lib / "src/lib.silk").write_text("pub fn decode() -> i32 { return 0 }\n")
    run("git", "init", "-q", cwd=lib)
    run("git", "add", ".", cwd=lib)
    run("git", "-c", "user.name=fixture", "-c", "user.email=test@example.org",
        "commit", "-qm", "v1", "--no-gpg-sign", cwd=lib)
    run("git", "tag", "v1.2.0", cwd=lib)
    run("git", "tag", "v1.3.0-rc.1", cwd=lib)
    (lib / "silk.toml").write_text('[package]\nname="codec"\nversion="1.4.0"\n')
    run("git", "-c", "user.name=fixture", "-c", "user.email=test@example.org",
        "commit", "-qam", "v1.4.0", "--no-gpg-sign", cwd=lib)
    run("git", "tag", "v1.4.0", cwd=lib)
    Path("src").mkdir()
    Path("src/main.silk").write_text("import codec { decode }\nfn main() -> i32 { return decode() }\n")
    config = ('[package]\nname="app"\nversion="1.0.0"\n[dependencies]\n'
              f'codec={{git="{lib}",version="^1.1.0"}}\nunused={{git="/missing",version="*"}}\n')
    Path("silk.toml").write_text(config)
    run(exe, "build", "--locked", ok=False)
    assert not Path("silk.lock").exists()
    # The second active edge excludes the preferred release. The solver
    # must restart discovery without publishing its abandoned choice.
    Path("silk.toml").write_text(config + f'compat={{git="{lib}",version="~1.2.0"}}\n')
    Path("src/main.silk").write_text("import codec\nimport compat\nfn main() -> i32 { return codec.decode() + compat.decode() }\n")
    run(exe, "build")
    lock = json.loads(Path("silk.lock").read_text())["sources"]
    assert list(lock) == ["app.codec", "app.compat"] and all(v["version"] == "1.2.0" for v in lock.values())
    run(exe, "build", "--locked", "--offline")
    run("git", "-c", "user.name=fixture", "-c", "user.email=test@example.org",
        "commit", "-qm", "changed", "--allow-empty", "--no-gpg-sign", cwd=lib)
    run("git", "tag", "-f", "v1.2.0", cwd=lib)
    assert "tag moved" in run(exe, "update", "compat", ok=False).stderr
    run(exe, "compile", ".silk-cache/requests/request.json")
    Path("silk.toml").write_text(config.replace(f'git="{lib}"', f'path="../lib"'))
    (lib / "src/lib.silk").write_text('''import std.env
import std.mem.system { SystemAllocator }
pub fn decode() -> i32 { return 0 }
fn helper() -> i32 {
  var sys = SystemAllocator.new()
  var result = env.get(sys.allocRef(), "NO_COLOR")
  return 0
}
pub fn load() -> i32 { return helper() }
''')
    Path("src/main.silk").write_text('''import codec { decode } with { host: none }
import codec { load } with { host: [env.read("NO_COLOR")] }
fn main() -> i32 { return decode() }
''')
    cold = run(exe, "permissions", "--json", "--strict").stdout
    assert cold == run(exe, "permissions", "--json", "--strict").stdout
    report = json.loads(cold)
    assert not report["entry"] and not report["bindings"][0]["effects"]
    assert 'env.read("NO_COLOR")' in report["bindings"][1]["effects"]
    run(exe, "build")
    source = lib / "src/lib.silk"
    source.write_text(source.read_text().replace("NO_COLOR", "OTHER"))
    error = run(exe, "build", ok=False).stderr
    assert "OTHER" in error and "helper" in error and "codec.load" in error
    Path("src/main.silk").write_text('import codec { load }\nfn main() -> i32 { return load() }\n')
    with Path("silk.toml").open("a") as f:
        f.write("[policy.imports.codec]\nload=[]\n")
    assert "codec.load" in run(exe, "build", ok=False).stderr
    Path("tasks.silk").write_text("this is invalid")
    Path("silk.toml").write_text('[package]\nname="app"\nsilk=">=999.0.0"\n')
    assert "requires Silk" in run(exe, "task", "greet", ok=False).stderr


def task_modes(root, cmd):
    # Reuse the guest snapshot. Exercise the real terminal decision and the
    # installed policy reader in separate processes, without touching user state.
    policy = root / "mode.toml"
    def subject(*args):
        denied = run(*cmd, "--deny-all", *args, ok=False)
        assert "--deny-all forbids" in denied.stderr and not denied.stdout
        return re.search(r"Subject ([0-9a-f]{64})", denied.stderr)[1]

    build = subject("compile")
    policy.write_text(f'subject="{build}"\n[allow]\nmode="build"\n')
    assert "submitted" in run(*cmd, "--policy", policy, "compile").stdout
    task = ["info"]
    native = subject(*task)
    policy.write_text(f'subject="{native}"\n[allow]\nmode="build"\n')
    assert "approval must specify" in run(*cmd, "--policy", policy, *task, ok=False).stderr
    policy.write_text(f'subject="{native}"\n[allow]\nmode="native"\n')
    assert "project=" in run(*cmd, "--policy", policy, *task).stdout
    run(*cmd, "--allow-all", *task, ok=False)  # CI requires policy
    ci = os.environ.pop("CI")
    try:
        # A task argument must never grant the supervisor unrestricted access.
        assert "approval required" in run(*cmd, *task, "--allow-all", ok=False).stderr
        assert "project=" in run(*cmd, "--allow-all", *task).stdout
        assert "approval required" in run(*cmd, *task, ok=False).stderr
        master, slave = os.openpty()
        try:
            os.write(master, b"remember all\n")
            approved = subprocess.run([*cmd, *task], stdin=slave, stderr=slave, stdout=subprocess.PIPE,
                                      text=True, timeout=30, check=True)
        finally:
            os.close(master)
            os.close(slave)
        assert "project=" in approved.stdout
        assert native in json.loads(run(exe, "permissions", "--list").stdout)
        assert "project=" in run(*cmd, *task).stdout
        assert "approval required" in run(*cmd, *task, "different", ok=False).stderr
        run(exe, "permissions", "--revoke", native)
        assert "approval required" in run(*cmd, *task, ok=False).stderr
    finally:
        os.environ["CI"] = ci


def guest(root):
    import sources
    import sandbox
    import runner
    rev = "a" * 40
    url = sources.github("example/demo")
    store = sources.HOME / "sources/v1"
    name = sources.key([url, rev])
    tree = store / name
    tree.mkdir(parents=True)
    build_task = """
fn compileTask(ctx: &mut build.TaskCtx) -> i32 {
  io.println("submitted")
  return ctx.submit({ .name = "guest", .entry = "src/main.silk", .root = "src", .backend = .Direct })
}
"""
    (tree / "tasks.silk").write_text(example.read_text().replace(
        '_ = b.task("info"', '_ = b.task("compile", "submit", compileTask)\n  _ = b.task("info"') + build_task)
    (tree / "src").mkdir()
    (tree / "src/lib.silk").write_text("pub fn value() -> i32 { return 0 }\n")
    (tree / "src/main.silk").write_text("fn main() -> i32 { return 0 }\n")
    (tree / "silk.toml").write_text('[package]\nname="demo"\n[tasks.greet]\nenv=["NO_COLOR"]\n'
                                    '[tasks.info]\nmode="native"\n[tasks.compile]\nmode="build"\n')
    sources.atomic(store / (name + ".json"), sources.fingerprint(tree))
    cmd = [exe, "x", "--offline", "github:example/demo@" + rev]
    info = json.loads(run(*cmd, "--inspect").stdout)
    assert info["declared"]["greet"]["env"] == ["NO_COLOR"]
    assert not (sources.HOME / "task-hosts").exists()
    task = ["greet", "--", "--name", "Ada"]
    first = run(*cmd, "--deny-all", *task)
    assert first.stdout.strip() == "Hello, Ada"
    stamp = re.search(r"Subject ([0-9a-f]{64})", first.stderr)[1]
    policy = root / "policy"
    policy.write_text(f'subject="{stamp}"\n[allow]\nenv=["NO_COLOR"]\n')
    run(*cmd, "--policy", policy, *task)
    run(*cmd, "--policy", policy, *task[:-1], "changed", ok=False)
    task_modes(root, cmd)
    # Use the exact same snapshot for a local native dependency. Approval
    # to launch an isolated task cannot authorize unrestricted native use.
    app = root / "consumer"
    (app / "src").mkdir(parents=True)
    (app / "src/main.silk").write_text("import demo { value }\nfn main() -> i32 { return value() }\n")
    (app / "silk.toml").write_text('[package]\nname="consumer"\n[dependencies]\n'
                                    f'demo={{git="github:example/demo",rev="{rev}"}}\n')
    blocked = run(exe, "build", "--offline", cwd=app, ok=False)
    digest = re.search(r"silk trust ([0-9a-f]{64})", blocked.stderr)[1]
    run(exe, "trust", digest, cwd=app)
    run(exe, "build", "--offline", cwd=app)
    run(exe, "permissions", "--revoke", digest, cwd=app)
    denied = run(exe, "compile", ".silk-cache/requests/request.json", cwd=app, ok=False)
    assert "revoked" in denied.stderr
    (tree / "extra").write_text("tampered")
    assert "integrity" in run(*cmd, "--inspect", ok=False).stderr
    secret = root / "secret"
    secret.write_text("hidden")
    os.environ["PRIVATE_TEST_VALUE"] = "hidden"
    c = root / "probe.c"
    c.write_text(r'''#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include <sys/socket.h>
int main(int argc, char **argv) {
    if (fopen(argv[1], "r") || getenv("PRIVATE_TEST_VALUE") || !getenv("PUBLIC_TEST_VALUE")) return 1;
    if (!fopen(argv[2], "r") || fopen(argv[3], "r")) return 4;
    if (socket(AF_INET, SOCK_STREAM, 0) >= 0 || fork() >= 0) return 2;
    if (symlink(argv[1], "/out/link") == 0 || fopen("/work/escape", "w")) return 3;
    return 0;
}''')
    binary = root / "probe"
    run("cc", c, "-o", binary)
    work = root / "work"
    work.mkdir()
    out = root / "out"
    out.mkdir()
    for grant, denied in (("first", "second"), ("second", "first")):
        inputs = root / grant
        inputs.mkdir()
        (inputs / grant).write_text("granted")
        code, _, err = sandbox.command(
            ["/bin/probe", str(secret), grant, denied], {"/bin/probe": binary, "/work": inputs},
            "/work", env={"PUBLIC_TEST_VALUE": "ok"}, writable={"/out": out})
        assert code == 0, (code, err)
    (out / "new").write_bytes(b"ok")
    (work / "escape").symlink_to(root)
    try:
        runner.publish(work, out, "escape/")
        raise AssertionError("followed a symlink")
    except OSError:
        assert not (root / "new").exists()
    sandbox.BWRAP = "/nonexistent"
    try:
        sandbox.command(["/bin/probe"], {}, "/")
        raise AssertionError("missing sandbox was accepted")
    except ValueError:
        pass


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp)
    os.environ.update(SILK_HOME=str(root / "home"), CI="1")
    (root / "app").mkdir()
    os.chdir(root / "app")
    resolution(root)
    guest(root)
print("Silk tool checks passed")
