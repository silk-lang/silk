"""Explain compiler evidence. Findings are never execution grants."""
import argparse
from collections import defaultdict, deque
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

from sources import HOME, atomic, key, read, require

OPAQUE = "native.opaque"
UNKNOWN = "dispatch.unknown"
RULE = re.compile(r'(?:env\.(?:read|write|list)|fs\.(?:read|write)|process|net|io|time|random)(?:\("(?:[^"\\]|\\.)*"\))?')
FUNCTION = re.compile(r"^function ([^( ]+)\(", re.M)
CALL = re.compile(r"\bcall(?:\.indirect)?\s+(@?[\w.$]+)")
LITERAL = re.compile(r"\s*(v\d+): (?:ptr|i64) = load ptr @(__silk_cv_\w+)( \+8)? align ")
FAMILIES = ("env", "fs", "net", "proc", "io", "time", "random", "mem", "collections", "text",
            "math", "path", "fmt", "unicode", "sort", "bytes", "iter", "prelude")


def symbol(module, name):
    return "silk_" + "".join(str(len(p)) + p for p in module.split(".")) + "__" + name


def operation(callee, literal=None):
    """Classify known standard APIs. Unknown calls never imply purity."""
    for family in FAMILIES:
        if callee.startswith(("silk_3std" + str(len(family)) + family,
                              "silk_inherent__std_" + family + "_", "silk_impl__std_" + family + "_")):
            break
    else:
        return OPAQUE
    fn = callee.split("__")[-1]
    if family == "env":
        if fn == "get":
            return "env.read(" + (json.dumps(literal) if literal is not None else "?") + ")"
        return {"listVars": "env.list", "setVar": "env.write", "unsetVar": "env.write",
                "monotonicNs": "time", "cwd": "fs.read", "currentExe": "fs.read"}.get(fn, "process")
    if family == "fs":
        if fn in ("readFile", "writeFile"):
            category = "fs.read" if fn == "readFile" else "fs.write"
            return category + "(" + (json.dumps(literal) if literal is not None else "?") + ")"
        if fn.startswith(("read", "stat", "lstat", "list", "scan", "exists", "walk", "cwd", "openRead")):
            return "fs.read"
        if fn.startswith(("write", "create", "mkdir", "remove", "chmod", "hardLink", "fsync")):
            return "fs.write"
        return UNKNOWN
    return {"proc": "process", "net": "net", "io": "io", "time": "time", "random": "random"}.get(family)


def graph(modules):
    nodes = defaultdict(list)
    for mod in modules.values():
        matches = list(FUNCTION.finditer(mod["ssa"]))
        for i, match in enumerate(matches):
            end = matches[i + 1].start() if i + 1 < len(matches) else len(mod["ssa"])
            calls = nodes[match[1]]
            if mod["opaque"]:
                calls.append(("<unsafe or foreign module>", None))
            literals = {}
            for line in mod["ssa"][match.end():end].splitlines():
                load = LITERAL.match(line)
                if load:
                    literals[load[1]] = (load[2], bool(load[3]))
                call = CALL.search(line)
                if not call:
                    if re.search(r"\b(?:asm|call(?:\.\w+)?)\b", line):
                        calls.append((None, None))
                    continue
                callee = call[1]
                # Only an adjacent address/length pair from the same immutable
                # str object identifies a direct literal. writeFile takes
                # an additional data slice after the path.
                args = re.findall(r"\bv\d+\b", line[call.end():])
                if callee.endswith("__writeFile"):
                    args = args[:-2]
                literal = None
                if len(args) >= 2 and args[-2] in literals:
                    sym, offset = literals[args[-2]]
                    if not offset and literals.get(args[-1]) == (sym, True):
                        literal = mod["strings"].get(sym)
                calls.append((callee[1:] if callee.startswith("@") else None, literal))
    return nodes


def resolve(modules, module, name):
    seen = set()
    while module in modules and (module, name) not in seen:
        seen.add((module, name))
        forwarded = [(e["target"], original) for e in modules[module]["imports"]
                     for original, alias, _, _, public in e["items"] if public and alias == name]
        if not forwarded:
            break
        module, name = forwarded[0]
    return symbol(module, name)


def label(name):
    if not name.startswith("silk_"):
        return name
    prefix, sep, fn = name[5:].partition("__")
    if not sep:
        return name
    parts = []
    while prefix:
        size = re.match(r"[1-9][0-9]?", prefix)
        if not size:
            return name
        # Package modules begin with the compiler's internal 0pkg segment.
        n = 4 if prefix.startswith("40pkg") else int(size[0])
        offset = 1 if prefix.startswith("40pkg") else len(size[0])
        parts.append(prefix[offset:offset+n])
        prefix = prefix[offset+n:]
    return ".".join([p for p in parts if p != "0pkg"] + [fn])


def explain(nodes, root):
    pending = deque([(root, [root], None)])
    seen = set()
    findings = {}
    while pending:
        fn, path, literal = pending.popleft()
        if fn in nodes:
            if fn in seen:
                continue
            seen.add(fn)
            for child, arg in nodes[fn]:
                pending.append((child, path + [child or "indirect call"], arg))
        else:
            action = operation(fn, literal) if fn else UNKNOWN
            if action:
                findings.setdefault(action, [label(p) for p in path])
    return findings


def assertion(text):
    if text.strip() == "none":
        return []
    text = text.strip()
    require(text.startswith("[") and text.endswith("]"), "expected host: none or host: [...]")
    rest = text[1:-1].strip()
    result = []
    while rest:
        match = RULE.match(rest)
        require(match, "invalid host assertion")
        result.append(match[0])
        rest = rest[match.end():].strip()
        if rest:
            require(rest.startswith(","), "expected comma between host operations")
            rest = rest[1:].strip()
    return result


def task_host(raw):
    # Registration and configuration can invoke arbitrary callbacks. Include
    # every emitted body here, even if it belongs to a different task.
    records = [json.loads(row) for row in raw.splitlines() if row.strip()]
    nodes = graph({m["module"]: m for m in records if "module" in m})
    actions = {OPAQUE}
    for calls in nodes.values():
        for fn, literal in calls:
            if fn not in nodes:
                effect = operation(fn, literal) if fn else UNKNOWN
                if effect:
                    actions.add(effect)
    return sorted(actions)


def analyze(raw):
    rows = [json.loads(row) for row in raw.splitlines() if row.strip()]
    modules = {m["module"]: m for m in rows if "module" in m}
    require(modules, "no module evidence")
    nodes = graph(modules)
    main = explain(nodes, "main") if "main" in nodes else {UNKNOWN: ["missing entry body"]}
    if any(m.get("native") for m in rows) or any(
            edge["foreign"] for m in modules.values() for edge in m["imports"]):
        main[OPAQUE] = ["foreign code or link inputs"]
    bindings = []
    for module, data in modules.items():
        for edge in data["imports"]:
            target = edge["target"]
            items = edge["items"] + [[n, n, "", edge["line"], False] for n in edge["members"]]
            for name, alias, host, line, public in items:
                if target.startswith("std.") and not host:
                    continue
                root = resolve(modules, target, name)
                effects = explain(nodes, root)
                if root not in nodes and not root.startswith("silk_3std"):
                    effects = {OPAQUE if edge["foreign"] else UNKNOWN: [root]}
                bindings.append(dict(module=module, source=data["path"], line=line, name=name,
                                     alias=alias, via=edge["spelling"] or target, target=target,
                                     assertion=assertion(host) if host else None, effects=effects))
    return dict(schema=1, entry=main, bindings=bindings,
                coverage="Static call evidence only. Native code shares all process grants.")


def report(raw, manifest, strict=False):
    # Policy is deliberately not part of the summaries. Re-evaluate all
    # ceilings on every hit, including both sides of a repeated import.
    stamp = key([hashlib.sha256(Path(__file__).read_bytes()).hexdigest(), hashlib.sha256(raw).hexdigest()])
    file = HOME / "reports" / (stamp + ".json")
    cached = read(file)
    if (isinstance(cached, dict) and cached.get("stamp") == stamp and "summary" in cached
            and cached.get("checksum") == key(cached["summary"])):
        summary = cached["summary"]
    else:
        summary = analyze(raw)
        atomic(file, {"stamp": stamp, "checksum": key(summary), "summary": summary})
    policy = manifest.get("policy", {})
    require(isinstance(policy, dict) and not set(policy) - {"imports"}, "unsupported policy")
    rules = policy.get("imports", {})
    for members in rules.values():
        for cap in members.values():
            require(isinstance(cap, list) and all(RULE.fullmatch(x) for x in cap), "invalid import policy")
    errors = []
    for item in summary["bindings"]:
        ceilings = [item["assertion"], rules.get(item["via"], {}).get(item["name"])]
        for effect, path in item["effects"].items():
            if any(cap is not None and effect not in cap and effect.partition("(")[0] not in cap
                   for cap in ceilings):
                errors.append(f'{item["source"]}:{item["line"]}: {item["via"]}.{item["name"]} '
                              f'exceeds host limit with {effect} via {" -> ".join(path)}')
    if strict:
        for effects in [summary["entry"], *(item["effects"] for item in summary["bindings"])]:
            for effect in effects:
                if effect in (UNKNOWN, OPAQUE) or "(?)" in effect:
                    errors.append("strict mode rejects " + effect)
    hover = defaultdict(dict)
    for item in summary["bindings"]:
        # Only fixed operation names are emitted into LSP Markdown.
        ops = sorted({s.partition("(")[0] for s in item["effects"]})
        hover[item["source"]][item["alias"]] = ", ".join(ops) or "no host operations found"
    for name, items in hover.items():
        digest = hashlib.sha256(name.encode() + b"\0" + Path(name).read_bytes()).hexdigest()
        path = HOME / "reports" / "hover" / digest
        if read(path) != items:
            atomic(path, items)
    return dict(summary, errors=sorted(set(errors)), evidence=stamp)


def check(path, facts):
    doc = tomllib.loads(Path(path).read_text()) if path else {}
    result = report(Path(facts).read_bytes(), doc)
    for error in result["errors"]:
        print(error)
    return int(bool(result["errors"]))


def run(exe, args):
    cli = argparse.ArgumentParser(prog="silk permissions", allow_abbrev=False)
    cli.add_argument("entry", nargs="?")
    cli.add_argument("--request", type=Path)
    cli.add_argument("--target")
    cli.add_argument("--list", action="store_true", help="show remembered grants")
    cli.add_argument("--revoke", metavar="DIGEST")
    cli.add_argument("--diff", type=Path, help="compare with an earlier JSON report")
    for flag in ("why", "json", "strict", "locked", "offline"):
        cli.add_argument("--" + flag, action="store_true")
    opts = cli.parse_args(args)
    if opts.list or opts.revoke:
        if opts.revoke:
            require(re.fullmatch(r"[a-f0-9]{64}", opts.revoke), "invalid grant digest")
        found = {}
        for kind in ("trust", "approvals"):
            for path in (HOME / kind).glob("*"):
                if not opts.revoke or path.name == opts.revoke:
                    found[path.name] = read(path)
                    if opts.revoke:
                        path.unlink()
        print(json.dumps(found, indent=2))
        return int(bool(opts.revoke and not found))
    root = Path.cwd()
    if opts.request:
        require(not opts.entry, "choose an entry or a request")
        request = read(opts.request)
        root = Path(request["projectRoot"])
        command = ["compile", "--permission-facts", str(opts.request)]
    else:
        command = ["build", "--permission-facts"]
        if opts.entry:
            require(not (opts.locked or opts.offline or opts.target), "use project mode for lock and target options")
            path = Path(opts.entry).absolute()
            command = ["--dump=permissions", "--root", str(path.parent), str(path)]
    if opts.target:
        command.extend(["--target", opts.target])
    for flag in ("offline", "locked"):
        if not opts.request and getattr(opts, flag):
            command.append("--" + flag)
    result = subprocess.run([exe, *command], capture_output=True)
    diagnostics, marker, raw = result.stderr.partition(b"\n--- silk permissions ---\n")
    sys.stderr.buffer.write(diagnostics)
    if result.returncode or not marker:
        return result.returncode or 1
    raw, end, tail = raw.partition(b"--- end permissions ---\n")
    require(end and not tail.strip(), "incomplete permission evidence")
    path = root / "silk.toml"
    doc = tomllib.loads(path.read_text()) if path.exists() else {}
    data = report(raw, doc, opts.strict)
    data["target"] = opts.target or (request["defaultTarget"] if opts.request else doc.get("package", {}).get("name"))
    if opts.diff:
        def findings(d):
            return {"entry " + x for x in d["entry"]} | {
                f'{b["module"]} {b["via"]}.{b["name"]} {x}' for b in d["bindings"] for x in b["effects"]}
        old, new = findings(read(opts.diff)), findings(data)
        data["changes"] = {"added": sorted(new - old), "removed": sorted(old - new)}
    if opts.json:
        print(json.dumps(data, indent=2, sort_keys=True))
    else:
        print(data["coverage"])
        def show(label, effects):
            print(label, ", ".join(effects) or "no host operations found")
            if opts.why:
                for path in effects.values():
                    print("  " + " -> ".join(path))
        show("entry", data["entry"])
        for item in data["bindings"]:
            show(f'{item["via"]}.{item["name"]} (line {item["line"]})', item["effects"])
        if "changes" in data:
            print(json.dumps(data["changes"]))
        for msg in data["errors"]:
            print(msg, file=sys.stderr)
    return int(bool(data["errors"]))
