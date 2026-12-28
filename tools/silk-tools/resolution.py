"""One transaction per live import graph. Discovery supplies only active edges."""
from sources import HOME, atomic, canonical, choose, key, read, require, resolve, serial


def transaction(folder, root):
    state = folder / "state"
    lock = root / "silk.lock"
    require(not lock.is_symlink(), "invalid lock path")
    if not state.exists():
        original = read(lock, {"schema": 1, "sources": {}})
        atomic(state, dict(original=original, choices=[], attempts=0, seen={}, rejected={}))
        atomic(folder / "candidate", original)
    return read(state)


def retry(folder, state, reason):
    # Reject the last unlocked choice, restore the preceding decisions and
    # rediscover. A lower release may have entirely different active imports.
    state["attempts"] += 1
    require(state["attempts"] <= 32, "version search exceeded 32 retries: " + reason)
    while state["choices"]:
        last = state["choices"].pop()
        source = last["source"]
        if last["version"]:
            state["rejected"].setdefault(source, []).append(last["version"])
            state["seen"] = {}
            atomic(folder / "state", state)
            atomic(folder / "candidate", state["original"])
            return None
        state["rejected"].pop(source, None)
    raise ValueError(state.get("conflict", reason))


def select(exe, folder, root, edge, url, spec, path, offline, locked):
    state = transaction(folder, root)
    source = key([canonical(url), path])
    chosen = state["seen"].get(source)
    pinned = state["original"]["sources"].get(edge)
    target = folder / "candidate"
    if chosen and not pinned and not locked:
        # Test against the existing selection before doing any tag discovery.
        try:
            choose(exe, spec, [chosen["version"]])
        except ValueError:
            reason = f'{chosen["edge"]} requires {chosen["spec"]}, {edge} requires {spec} from {url}'
            state["conflict"] = reason
            return retry(folder, state, reason)
        doc = read(target)
        doc["sources"][edge] = dict(doc["sources"][chosen["edge"]], selector=spec)
        atomic(target, doc)
    try:
        result = resolve(exe, url, spec, path, target, edge, offline=offline, locked=locked,
                         rejected=state["rejected"].get(source, []))
    except ValueError as error:
        if pinned or offline or locked or not str(error).startswith("no release satisfies"):
            raise
        state["choices"] = [c for c in state["choices"] if c["source"] != source]
        state["rejected"].pop(source, None)
        return retry(folder, state, str(error))
    _, entry = result
    if chosen and chosen["rev"] != entry["rev"]:
        reason = f'{chosen["edge"]} and {edge} resolve to different revisions of {url}'
        return retry(folder, state, reason)
    if not chosen:
        state["seen"][source] = dict(edge=edge, spec=spec, version=entry["version"], rev=entry["rev"])
        if not pinned:
            state["choices"] = [c for c in state["choices"] if c["source"] != source]
            state["choices"].append(dict(source=source, version=entry["version"]))
    atomic(folder / "state", state)
    return result


def commit(folder, root):
    lock = root / "silk.lock"
    original = read(folder / "state")["original"]
    proposed = read(folder / "candidate")
    with serial(HOME / "locks" / key(str(lock.absolute()))):
        current = read(lock, {"schema": 1, "sources": {}})
        changed = False
        for edge, entry in proposed["sources"].items():
            old = original["sources"].get(edge)
            if entry == old:
                continue
            require(current["sources"].get(edge) in (old, entry), "lock changed during discovery")
            current["sources"][edge] = entry
            changed = True
        if changed:
            atomic(lock, current)
