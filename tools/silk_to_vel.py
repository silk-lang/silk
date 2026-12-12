#!/usr/bin/env python3
"""Mechanical Silk -> Vel pre-translator for accelerating self-hosting ports.

Performs comment- and string-aware deterministic rewrites from Silk (.silk)
source files to draft Vel (.vel) files, and prints a concise checklist of
remaining manual migration spots.

Usage:
  python3 tools/silk_to_vel.py path/to/File.silk -o out/file.vel
  python3 tools/silk_to_vel.py compiler/src/semantic -o /tmp/draft_semantic
  python3 tools/silk_to_vel.py --self-test
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import os
from pathlib import Path
import re
import sys
from typing import Dict, List, Optional, Sequence, Set, Tuple


# ---------------------------------------------------------------------------
# Token model & comment/string-aware lexer
# ---------------------------------------------------------------------------

@dataclass
class Token:
    kind: str  # IDENT, NUMBER, STR, BYTE_STR, CHAR, LIFETIME, LINE_COMMENT, BLOCK_COMMENT, OP, NEWLINE, WS
    text: str
    line: int


MULTI_CHAR_OPS = (
    "...",
    "..=",
    "<<=",
    ">>=",
    "=>",
    "->",
    "::",
    ":=",
    "..",
    "&&",
    "||",
    "==",
    "!=",
    "<=",
    ">=",
    "<<",
    ">>",
    "|>",
    ".*",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "&=",
    "|=",
    "^=",
)

NUM_TYPES = {
    "u8", "u16", "u32", "u64", "usize",
    "i8", "i16", "i32", "i64", "isize",
    "f32", "f64",
}

CAST_TARGET_MAP = {
    "U8": "u8",
    "U16": "u16",
    "U32": "u32",
    "U64": "u64",
    "Usize": "usize",
    "I8": "i8",
    "I16": "i16",
    "I32": "i32",
    "I64": "i64",
    "Isize": "isize",
    "F32": "f32",
    "F64": "f64",
}

NUM_CONST_MAP: Dict[Tuple[str, str], str] = {
    ("usize", "ZERO"): "(usize)0",
    ("usize", "ONE"): "(usize)1",
    ("usize", "MAX"): "~(usize)0",
    ("u64", "ZERO"): "(u64)0",
    ("u64", "ONE"): "(u64)1",
    ("u64", "MAX"): "~(u64)0",
    ("u32", "ZERO"): "(u32)0",
    ("u32", "ONE"): "(u32)1",
    ("u32", "MAX"): "~(u32)0",
    ("u16", "ZERO"): "(u16)0",
    ("u16", "ONE"): "(u16)1",
    ("u16", "MAX"): "(u16)0xFFFF",
    ("u8", "ZERO"): "(u8)0",
    ("u8", "ONE"): "(u8)1",
    ("u8", "MAX"): "(u8)0xFF",
    ("isize", "ZERO"): "(isize)0",
    ("isize", "ONE"): "(isize)1",
    ("i64", "ZERO"): "(i64)0",
    ("i64", "ONE"): "(i64)1",
    ("i64", "MAX"): "9223372036854775807LL",
    ("i64", "MIN"): "(-9223372036854775807LL - 1)",
    ("i32", "ZERO"): "(i32)0",
    ("i32", "ONE"): "(i32)1",
    ("i32", "MAX"): "2147483647",
    ("i32", "MIN"): "(-2147483647 - 1)",
}

BINARY_NUM_OP_MAP: Dict[str, str] = {
    "wrappingAdd": "+",
    "add": "+",
    "wrappingSubtract": "-",
    "wrappingMultiply": "*",
    "bitAnd": "&",
    "bitOr": "|",
    "bitXor": "^",
    "shiftLeft": "<<",
    "shiftRight": ">>",
}

STD_NUM_FN_MAP: Dict[Tuple[str, str], Tuple[str, int, bool]] = {
    # (type, method): (std_num_fn, arity, cast_second_arg_to_u32)
    ("u64", "rotateLeft"): ("rotl64", 2, True),
    ("u64", "rotateRight"): ("rotr64", 2, True),
    ("u32", "rotateLeft"): ("rotl32", 2, True),
    ("u32", "rotateRight"): ("rotr32", 2, True),
    ("u64", "trailingZeros"): ("ctz64", 1, False),
    ("u32", "trailingZeros"): ("ctz32", 1, False),
    ("u64", "leadingZeros"): ("clz64", 1, False),
    ("u32", "leadingZeros"): ("clz32", 1, False),
    ("u64", "countOnes"): ("popcount64", 1, False),
    ("u32", "countOnes"): ("popcount32", 1, False),
    ("f64", "toBits"): ("f64ToBits", 1, False),
    ("f64", "fromBits"): ("f64FromBits", 1, False),
    ("f32", "toBits"): ("f32ToBits", 1, False),
    ("f32", "fromBits"): ("f32FromBits", 1, False),
}

# Exact mapping of `import silk.*` modules to Vel `std.*` imports or guidance comments.
SILK_IMPORT_MAP: Dict[str, Optional[str]] = {
    # Built-ins / auto-Copy / primitive types -> dropped cleanly
    "silk.core.option": None,
    "silk.core.result": None,
    "silk.core.ownership": None,
    "silk.core.bool": None,
    "silk.num.u8": None,
    "silk.num.u16": None,
    "silk.num.u32": None,
    "silk.num.u64": None,
    "silk.num.usize": None,
    "silk.num.i8": None,
    "silk.num.i16": None,
    "silk.num.i32": None,
    "silk.num.i64": None,
    "silk.num.isize": None,
    "silk.num.f32": None,
    "silk.num.f64": None,
    # Direct stdlib equivalents
    "silk.collections.list": "import std.collections.vec { Vec } // migrated from silk.collections.list",
    "silk.collections.bytes": "import std.collections.bytes { ByteBuf } // migrated from silk.collections.bytes",
    "silk.collections.slice": "// TODO(silk->vel): silk.collections.slice -> built-in slices (&[T] / &mut [T])",
    "silk.collections.hash": "import std.hash // TODO(silk->vel): verify Hash.mix/combine parity",
    "silk.mem.allocator": "import std.mem.allocator { AllocRef }\nimport std.mem.layout { AllocError }",
    "silk.mem.pointer": "// TODO(silk->vel): silk.mem.pointer -> use raw pointers or std.encoding.endian",
    "silk.core.order": "import std.mem.ops { Ordering }",
    "silk.core.effect": "// TODO(silk->vel): silk.core.effect -> built-in Effect",
    "silk.encoding.endian": "import std.encoding.endian",
    "silk.crypto.sha2": "import std.crypto.sha2",
    "silk.num.wide_int": "import std.num.wide_int",
    "silk.num.decimal": "import std.num.decimal",
    "silk.text.string": "import std.text // TODO(silk->vel): use str / std.text",
    "silk.text.unicode": "import std.text.unicode",
    "silk.text.format": "import std.fmt",
    "silk.io.writer": "import std.io.writer",
    "silk.io.writer_native": "import std.io",
    "silk.io.standard_input": "import std.io",
    "silk.io.standard_input_native": "import std.io",
    "silk.system.filesystem": "import std.fs // TODO(silk->vel): migrate filesystem API",
    "silk.system.filesystem_native": "import std.fs // TODO(silk->vel): migrate filesystem_native",
    "silk.system.filesystem_machine": "import std.fs // TODO(silk->vel): migrate filesystem_machine",
    "silk.system.file_time": "import std.fs // TODO(silk->vel): migrate file_time",
    "silk.system.mapped_file": "import std.fs // TODO(silk->vel): migrate mapped_file",
    "silk.system.host_input": "import std.env // TODO(silk->vel): migrate host_input",
    "silk.system.host_path": "import std.path",
    "silk.system.child_process": "import std.proc // TODO(silk->vel): migrate child_process",
    "silk.system.child_process_native": "import std.proc // TODO(silk->vel): migrate child_process_native",
    "silk.system.subprocess": "import std.proc // TODO(silk->vel): migrate subprocess",
    "silk.system.monotonic_clock": "import std.time",
    "silk.system.monotonic_clock_native": "import std.time",
    "silk.time.mark": "import std.time",
    "silk.time.duration": "import std.time",
    "silk.concurrency.thread": "import std.thread",
    "silk.concurrency.thread_native": "import std.thread",
    "silk.concurrency.thread_pool": "import std.runtime",
    "silk.concurrency.fiber": "import std.runtime",
    "silk.schema.toml": "import std.schema.toml",
    "silk.schema.schema": "import std.schema",
    "silk.schema.issue": "import std.schema",
    "silk.json.value": "import std.json",
    "silk.json.scanner": "import std.json",
    "silk.testing.testing": "import std.testing",
    "silk.cli.command": "import std.cli",
    "silk.cli.task": "import std.cli",
    "silk.build.tasks": "import std.build",
    "silk.build.step": "import std.build",
    "silk.build.publish": "import std.build",
    "silk.build.graph": "import std.build",
    "silk.build.toolchain": "import std.os.toolchain",
    "silk.simd.byte_scan": "import std.text.scan",
}

SPECIAL_SNAKE_NAMES = {
    "CTarget": "ctarget",
    "CImport": "cimport",
    "AArch64": "aarch64",
    "X86": "x86",
}


def camel_to_snake(name: str) -> str:
    """Convert a Silk CamelCase module name to Vel snake_case."""
    if name in SPECIAL_SNAKE_NAMES:
        return SPECIAL_SNAKE_NAMES[name]
    # Handle known compiler prefixes cleanly so AArch64Emit -> aarch64_emit, X86Emit -> x86_emit.
    for prefix, repl in (("AArch64", "aarch64_"), ("X8664", "x8664_"), ("X86", "x86_")):
        if name.startswith(prefix) and len(name) > len(prefix):
            return repl + camel_to_snake(name[len(prefix):])
    s1 = re.sub(r"(.)([A-Z][a-z]+)", r"\1_\2", name)
    return re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", s1).lower()


def tokenize(src: str) -> List[Token]:
    """Lossless comment- and string-aware tokenizer for Silk/Vel source."""
    tokens: List[Token] = []
    n = len(src)
    i = 0
    line = 1

    while i < n:
        ch = src[i]

        # Newlines
        if ch == "\n":
            tokens.append(Token("NEWLINE", "\n", line))
            line += 1
            i += 1
            continue
        if ch == "\r":
            if i + 1 < n and src[i + 1] == "\n":
                tokens.append(Token("NEWLINE", "\r\n", line))
                i += 2
            else:
                tokens.append(Token("NEWLINE", "\r", line))
                i += 1
            line += 1
            continue

        # Horizontal whitespace
        if ch in (" ", "\t"):
            start = i
            while i < n and src[i] in (" ", "\t"):
                i += 1
            tokens.append(Token("WS", src[start:i], line))
            continue

        # Line comment (//, ///, //!)
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            start = i
            while i < n and src[i] not in ("\n", "\r"):
                i += 1
            tokens.append(Token("LINE_COMMENT", src[start:i], line))
            continue

        # Block comment (supports nesting)
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            start = i
            start_line = line
            i += 2
            depth = 1
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if src[i] == "\n":
                        line += 1
                    i += 1
            tokens.append(Token("BLOCK_COMMENT", src[start:i], start_line))
            continue

        # Byte string literal: b"..."
        if ch == "b" and i + 1 < n and src[i + 1] == '"':
            start = i
            start_line = line
            i += 2
            while i < n:
                c = src[i]
                if c == "\\" and i + 1 < n:
                    if src[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if c == '"':
                    i += 1
                    break
                if c == "\n":
                    line += 1
                i += 1
            tokens.append(Token("BYTE_STR", src[start:i], start_line))
            continue

        # Regular string literal: "..."
        if ch == '"':
            start = i
            start_line = line
            i += 1
            while i < n:
                c = src[i]
                if c == "\\" and i + 1 < n:
                    if src[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if c == '"':
                    i += 1
                    break
                if c == "\n":
                    line += 1
                i += 1
            tokens.append(Token("STR", src[start:i], start_line))
            continue

        # Char literal vs lifetime ('static, 'a)
        if ch == "'":
            start = i
            # Escaped char literal: '\n', '\x1f', '\''
            if i + 1 < n and src[i + 1] == "\\":
                i += 2
                while i < n and src[i] != "'" and src[i] != "\n":
                    i += 1
                if i < n and src[i] == "'":
                    i += 1
                tokens.append(Token("CHAR", src[start:i], line))
                continue
            # Single-char literal: 'a'
            if i + 2 < n and src[i + 1] != "\n" and src[i + 2] == "'":
                i += 3
                tokens.append(Token("CHAR", src[start:i], line))
                continue
            # Lifetime: 'ident
            if i + 1 < n and (src[i + 1].isalpha() or src[i + 1] == "_"):
                i += 2
                while i < n and (src[i].isalnum() or src[i] == "_"):
                    i += 1
                tokens.append(Token("LIFETIME", src[start:i], line))
                continue
            tokens.append(Token("OP", "'", line))
            i += 1
            continue

        # Identifiers / keywords
        if ch.isalpha() or ch == "_":
            start = i
            while i < n and (src[i].isalnum() or src[i] == "_"):
                i += 1
            tokens.append(Token("IDENT", src[start:i], line))
            continue

        # Numeric literals
        if ch.isdigit():
            start = i
            if ch == "0" and i + 1 < n and src[i + 1] in ("x", "X", "b", "B", "o", "O"):
                i += 2
                while i < n and (src[i].isalnum() or src[i] == "_"):
                    i += 1
            else:
                while i < n and (src[i].isdigit() or src[i] == "_"):
                    i += 1
                if i + 1 < n and src[i] == "." and src[i + 1].isdigit():
                    i += 1
                    while i < n and (src[i].isdigit() or src[i] == "_"):
                        i += 1
                if i < n and src[i] in ("e", "E"):
                    i += 1
                    if i < n and src[i] in ("+", "-"):
                        i += 1
                    while i < n and (src[i].isdigit() or src[i] == "_"):
                        i += 1
                while i < n and (src[i].isalpha() or src[i].isdigit() or src[i] == "_"):
                    i += 1
            tokens.append(Token("NUMBER", src[start:i], line))
            continue

        # Multi-character operators / punctuation
        matched_op = None
        for op in MULTI_CHAR_OPS:
            if src.startswith(op, i):
                matched_op = op
                break
        if matched_op is not None:
            tokens.append(Token("OP", matched_op, line))
            i += len(matched_op)
            continue

        tokens.append(Token("OP", ch, line))
        i += 1

    return tokens


def detokenize(tokens: Sequence[Token]) -> str:
    return "".join(t.text for t in tokens)


# ---------------------------------------------------------------------------
# Token navigation helpers
# ---------------------------------------------------------------------------

TRIVIA_KINDS = {"WS", "NEWLINE", "LINE_COMMENT", "BLOCK_COMMENT"}
INLINE_TRIVIA_KINDS = {"WS", "BLOCK_COMMENT"}


def next_sig(tokens: Sequence[Token], idx: int) -> Optional[int]:
    """Next non-trivia token index starting at idx."""
    n = len(tokens)
    while idx < n and tokens[idx].kind in TRIVIA_KINDS:
        idx += 1
    return idx if idx < n else None


def prev_sig(tokens: Sequence[Token], idx: int) -> Optional[int]:
    """Previous non-trivia token index strictly before idx."""
    i = idx - 1
    while i >= 0 and tokens[i].kind in TRIVIA_KINDS:
        i -= 1
    return i if i >= 0 else None


def next_sig_same_line(tokens: Sequence[Token], idx: int) -> Optional[int]:
    n = len(tokens)
    while idx < n and tokens[idx].kind in INLINE_TRIVIA_KINDS:
        idx += 1
    if idx < n and tokens[idx].kind not in ("NEWLINE", "LINE_COMMENT"):
        return idx
    return None


def find_matching(tokens: Sequence[Token], open_idx: int, open_ch: str, close_ch: str) -> Optional[int]:
    """Find index of matching closing delimiter for open_idx."""
    depth = 0
    for i in range(open_idx, len(tokens)):
        t = tokens[i]
        if t.kind == "OP":
            if t.text == open_ch:
                depth += 1
            elif t.text == close_ch:
                depth -= 1
                if depth == 0:
                    return i
    return None


def find_matching_angle(tokens: Sequence[Token], open_idx: int) -> Optional[int]:
    """Find matching `>` for generic `<...>` starting at open_idx (aware of `>>` and nested parens/brackets)."""
    depth = 0
    paren = 0
    bracket = 0
    for i in range(open_idx, len(tokens)):
        t = tokens[i]
        if t.kind == "OP":
            if t.text == "(":
                paren += 1
            elif t.text == ")":
                paren -= 1
            elif t.text == "[":
                bracket += 1
            elif t.text == "]":
                bracket -= 1
            elif paren == 0 and bracket == 0:
                if t.text == "<":
                    depth += 1
                elif t.text == ">":
                    depth -= 1
                    if depth == 0:
                        return i
                elif t.text == ">>":
                    depth -= 2
                    if depth <= 0:
                        return i
                elif t.text in (";", "{", "}"):
                    return None
    return None


def split_top_level_args(tokens: Sequence[Token], start: int, end: int) -> List[List[Token]]:
    """Split tokens[start:end] on top-level commas."""
    args: List[List[Token]] = []
    cur: List[Token] = []
    p = b = c = 0
    for i in range(start, end):
        t = tokens[i]
        if t.kind == "OP":
            if t.text == "(":
                p += 1
            elif t.text == ")":
                p -= 1
            elif t.text == "[":
                b += 1
            elif t.text == "]":
                b -= 1
            elif t.text == "{":
                c += 1
            elif t.text == "}":
                c -= 1
            elif t.text == "," and p == 0 and b == 0 and c == 0:
                args.append(cur)
                cur = []
                continue
        cur.append(t)
    if any(t.kind not in TRIVIA_KINDS for t in cur):
        args.append(cur)
    return args


def trim_tokens(toks: Sequence[Token]) -> List[Token]:
    s = 0
    e = len(toks)
    while s < e and toks[s].kind in ("WS", "NEWLINE"):
        s += 1
    while e > s and toks[e - 1].kind in ("WS", "NEWLINE"):
        e -= 1
    return list(toks[s:e])


def is_simple_atom(toks: Sequence[Token]) -> bool:
    """Return True if expression tokens do not need outer parens when cast with `(T)expr`."""
    sig = [t for t in toks if t.kind not in TRIVIA_KINDS]
    if not sig:
        return True
    if len(sig) == 1 and sig[0].kind in ("IDENT", "NUMBER", "CHAR"):
        return True
    # Balanced (...) already wrapped
    if sig[0].kind == "OP" and sig[0].text == "(" and sig[-1].kind == "OP" and sig[-1].text == ")":
        depth = 0
        wrapped = True
        for k, t in enumerate(sig):
            if t.kind == "OP" and t.text == "(":
                depth += 1
            elif t.kind == "OP" and t.text == ")":
                depth -= 1
                if depth == 0 and k != len(sig) - 1:
                    wrapped = False
                    break
        if wrapped:
            return True
    # Pure postfix chain: ident / field / index / call (no binary operators)
    p = b = 0
    for t in sig:
        if t.kind == "OP":
            if t.text == "(":
                p += 1
            elif t.text == ")":
                p -= 1
            elif t.text == "[":
                b += 1
            elif t.text == "]":
                b -= 1
            elif p == 0 and b == 0 and t.text not in (".", ".*"):
                return False
    return True


def wrap_if_needed(toks: Sequence[Token], line: int) -> List[Token]:
    trimmed = trim_tokens(toks)
    if is_simple_atom(trimmed):
        return trimmed
    return [Token("OP", "(", line)] + trimmed + [Token("OP", ")", line)]


# ---------------------------------------------------------------------------
# Transformation stats & checklist tracking
# ---------------------------------------------------------------------------

@dataclass
class TransformStats:
    imports_rewritten: int = 0
    imports_dropped: int = 0
    byte_strings: int = 0
    let_bindings: int = 0
    unions_to_enums: int = 0
    services_to_interfaces: int = 0
    impl_copy_stripped: int = 0
    moves_stripped: int = 0
    option_result_rewrites: int = 0
    numeric_rewrites: int = 0
    struct_literals_rewritten: int = 0
    array_types_rewritten: int = 0
    deref_rewrites: int = 0
    length_to_len: int = 0
    unit_returns_cleaned: int = 0
    if_while_parens: int = 0
    match_commas: int = 0
    semicolons_added: int = 0
    std_num_fns_used: Set[str] = field(default_factory=set)
    manual_spots: Dict[str, List[int]] = field(default_factory=dict)

    def add_manual(self, category: str, line: int) -> None:
        self.manual_spots.setdefault(category, []).append(line)

    def total_rewrites(self) -> int:
        return (
            self.imports_rewritten
            + self.imports_dropped
            + self.byte_strings
            + self.let_bindings
            + self.unions_to_enums
            + self.services_to_interfaces
            + self.impl_copy_stripped
            + self.moves_stripped
            + self.option_result_rewrites
            + self.numeric_rewrites
            + self.struct_literals_rewritten
            + self.array_types_rewritten
            + self.deref_rewrites
            + self.length_to_len
            + self.unit_returns_cleaned
            + self.if_while_parens
            + self.match_commas
            + self.semicolons_added
        )


# ---------------------------------------------------------------------------
# Transformation passes
# ---------------------------------------------------------------------------

def detect_struct_length_field(tokens: Sequence[Token]) -> bool:
    """Return True if any struct in this file declares a field named `length:`."""
    n = len(tokens)
    i = 0
    while i < n:
        if tokens[i].kind == "IDENT" and tokens[i].text == "struct":
            j = next_sig(tokens, i + 1)
            # Scan forward to `{`
            while j is not None and not (tokens[j].kind == "OP" and tokens[j].text in ("{", ";")):
                j = next_sig(tokens, j + 1)
            if j is not None and tokens[j].text == "{":
                close = find_matching(tokens, j, "{", "}")
                if close is not None:
                    k = j + 1
                    while k < close:
                        if tokens[k].kind == "IDENT" and tokens[k].text == "length":
                            nxt = next_sig(tokens, k + 1)
                            if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text == ":":
                                return True
                        k += 1
                    i = close + 1
                    continue
        i += 1
    return False


def pass_imports(tokens: List[Token], stats: TransformStats, snake_imports: bool) -> List[Token]:
    """Rewrite `import silk.*` -> `std.*` / comments and optionally snake_case local imports."""
    out: List[Token] = []
    emitted_lines: Set[str] = set()
    n = len(tokens)
    i = 0

    while i < n:
        # Match line-start `[pub] import <mod.path> [{ ... }] [as Alias]`
        is_line_start = (i == 0) or (tokens[i - 1].kind == "NEWLINE") or (
            tokens[i - 1].kind == "WS" and (i == 1 or tokens[i - 2].kind == "NEWLINE")
        )
        if is_line_start and tokens[i].kind == "IDENT" and tokens[i].text in ("import", "pub"):
            start = i
            is_pub = False
            cur = i
            if tokens[cur].text == "pub":
                nxt = next_sig_same_line(tokens, cur + 1)
                if nxt is not None and tokens[nxt].kind == "IDENT" and tokens[nxt].text == "import":
                    is_pub = True
                    cur = nxt
                else:
                    out.append(tokens[i])
                    i += 1
                    continue

            # Collect until end of import statement (handle multiline `{ ... }` too).
            j = cur + 1
            brace_depth = 0
            while j < n:
                if tokens[j].kind == "OP" and tokens[j].text == "{":
                    brace_depth += 1
                elif tokens[j].kind == "OP" and tokens[j].text == "}":
                    brace_depth = max(0, brace_depth - 1)
                elif tokens[j].kind == "NEWLINE" and brace_depth == 0:
                    break
                j += 1

            stmt_tokens = tokens[start:j]
            # Parse module path tokens right after `import`
            p = cur + 1
            while p < j and tokens[p].kind == "WS":
                p += 1
            path_start = p
            path_parts: List[str] = []
            while p < j:
                if tokens[p].kind == "IDENT":
                    path_parts.append(tokens[p].text)
                    p += 1
                    if p < j and tokens[p].kind == "OP" and tokens[p].text == ".":
                        p += 1
                        continue
                    break
                break
            path_end = p
            mod_path = ".".join(path_parts)

            if mod_path.startswith("silk."):
                if mod_path in SILK_IMPORT_MAP:
                    mapped = SILK_IMPORT_MAP[mod_path]
                    if mapped is None:
                        stats.imports_dropped += 1
                        # Consume trailing newline too so we don't leave blank line bursts
                        if j < n and tokens[j].kind == "NEWLINE":
                            j += 1
                        # Also remove leading indentation on this line if any
                        if out and out[-1].kind == "WS":
                            out.pop()
                        i = j
                        continue
                    stats.imports_rewritten += 1
                    lines_to_emit = []
                    for line_str in mapped.split("\n"):
                        prefixed = ("pub " + line_str) if (is_pub and line_str.startswith("import ")) else line_str
                        if prefixed not in emitted_lines:
                            emitted_lines.add(prefixed)
                            lines_to_emit.append(prefixed)
                    if lines_to_emit:
                        out.extend(tokenize("\n".join(lines_to_emit)))
                        i = j
                    else:
                        if j < n and tokens[j].kind == "NEWLINE":
                            j += 1
                        if out and out[-1].kind == "WS":
                            out.pop()
                        i = j
                    continue
                else:
                    stats.imports_rewritten += 1
                    raw_text = detokenize(stmt_tokens).strip()
                    out.append(Token("LINE_COMMENT", f"// TODO(silk->vel): {raw_text}", tokens[start].line))
                    i = j
                    continue
            elif snake_imports and path_parts:
                new_parts = [camel_to_snake(seg) if any(c.isupper() for c in seg) else seg for seg in path_parts]
                if new_parts != path_parts:
                    stats.imports_rewritten += 1
                    out.extend(tokens[start:path_start])
                    out.extend(tokenize(".".join(new_parts)))
                    out.extend(tokens[path_end:j])
                    i = j
                    continue

        out.append(tokens[i])
        i += 1

    return out


def pass_strip_impl_copy(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Strip Silk `impl[<...>] Copy for <Type> {}` boilerplate."""
    out: List[Token] = []
    n = len(tokens)
    i = 0

    while i < n:
        if tokens[i].kind == "IDENT" and tokens[i].text == "impl":
            j = next_sig(tokens, i + 1)
            # Optional generic params `<...>`
            if j is not None and tokens[j].kind == "OP" and tokens[j].text == "<":
                close_ang = find_matching_angle(tokens, j)
                if close_ang is not None:
                    j = next_sig(tokens, close_ang + 1)
            if j is not None and tokens[j].kind == "IDENT" and tokens[j].text == "Copy":
                k = next_sig(tokens, j + 1)
                if k is not None and tokens[k].kind == "IDENT" and tokens[k].text == "for":
                    # Advance to `{` then matching `}`
                    m = k + 1
                    while m < n and not (tokens[m].kind == "OP" and tokens[m].text == "{"):
                        m += 1
                    if m < n:
                        close = find_matching(tokens, m, "{", "}")
                        if close is not None:
                            # Ensure empty body
                            inner = next_sig(tokens, m + 1)
                            if inner == close:
                                stats.impl_copy_stripped += 1
                                # Drop preceding horizontal whitespace on same line and trailing newline
                                if out and out[-1].kind == "WS":
                                    out.pop()
                                end = close + 1
                                while end < n and tokens[end].kind == "WS":
                                    end += 1
                                if end < n and tokens[end].kind == "NEWLINE":
                                    end += 1
                                # Also swallow one extra blank line if both sides are blank
                                if (
                                    end < n
                                    and tokens[end].kind == "NEWLINE"
                                    and out
                                    and out[-1].kind == "NEWLINE"
                                ):
                                    end += 1
                                i = end
                                continue
        out.append(tokens[i])
        i += 1

    return out


def pass_basic_tokens(tokens: List[Token], stats: TransformStats, has_length_field: bool) -> List[Token]:
    """Rewrite `b"..."`, `union`->`enum`, `service`->`interface`, `move`, `-> ()`, `return ()`, `[T; N]`, `.*`, `.length`."""
    out: List[Token] = []
    n = len(tokens)
    i = 0

    while i < n:
        tok = tokens[i]

        # 1. Byte strings: b"..." -> "..."
        if tok.kind == "BYTE_STR":
            stats.byte_strings += 1
            out.append(Token("STR", tok.text[1:], tok.line))
            i += 1
            continue

        # 2. `union Name` -> `enum Name` (at declaration position)
        if tok.kind == "IDENT" and tok.text == "union":
            prv = prev_sig(tokens, i)
            is_decl = prv is None or (
                (tokens[prv].kind == "IDENT" and tokens[prv].text == "pub")
                or (tokens[prv].kind == "OP" and tokens[prv].text in ("}", ";"))
                or (prv < i and any(t.kind == "NEWLINE" for t in tokens[prv:i]))
            )
            nxt = next_sig(tokens, i + 1)
            if is_decl and nxt is not None and tokens[nxt].kind == "IDENT":
                stats.unions_to_enums += 1
                out.append(Token("IDENT", "enum", tok.line))
                i += 1
                continue

        # 3. `service Name` -> `interface Name`
        if tok.kind == "IDENT" and tok.text == "service":
            nxt = next_sig(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "IDENT":
                stats.services_to_interfaces += 1
                out.append(Token("IDENT", "interface", tok.line))
                i += 1
                continue

        # 4. Strip Silk `move ` keyword (but preserve `move ||` / `move effect`)
        if tok.kind == "IDENT" and tok.text == "move":
            nxt = next_sig(tokens, i + 1)
            if nxt is not None and not (
                (tokens[nxt].kind == "OP" and tokens[nxt].text in ("|", "||"))
                or (tokens[nxt].kind == "IDENT" and tokens[nxt].text == "effect")
            ):
                stats.moves_stripped += 1
                i += 1
                if i < n and tokens[i].kind == "WS":
                    i += 1
                continue

        # 5. Function void return `-> ()` -> omit
        if tok.kind == "OP" and tok.text == "->":
            p1 = next_sig(tokens, i + 1)
            if p1 is not None and tokens[p1].kind == "OP" and tokens[p1].text == "(":
                p2 = next_sig(tokens, p1 + 1)
                if p2 is not None and tokens[p2].kind == "OP" and tokens[p2].text == ")":
                    stats.unit_returns_cleaned += 1
                    # Drop single space before `->` if present
                    if out and out[-1].kind == "WS":
                        out.pop()
                    i = p2 + 1
                    continue

        # 6. `return ()` -> `return`
        if tok.kind == "IDENT" and tok.text == "return":
            p1 = next_sig_same_line(tokens, i + 1)
            if p1 is not None and tokens[p1].kind == "OP" and tokens[p1].text == "(":
                p2 = next_sig_same_line(tokens, p1 + 1)
                if p2 is not None and tokens[p2].kind == "OP" and tokens[p2].text == ")":
                    stats.unit_returns_cleaned += 1
                    out.append(tok)
                    i = p2 + 1
                    continue

        # 7. Fixed-size array type `[T; N]` -> `[N]T` (only when preceded by `:`, `->`, `<`, `,`, `&`, `mut`)
        if tok.kind == "OP" and tok.text == "[":
            prv = prev_sig(tokens, i)
            in_type_ctx = prv is not None and (
                (tokens[prv].kind == "OP" and tokens[prv].text in (":", "->", "<", ",", "&"))
                or (tokens[prv].kind == "IDENT" and tokens[prv].text == "mut")
            )
            if in_type_ctx:
                close = find_matching(tokens, i, "[", "]")
                if close is not None:
                    # Find top-level `;` inside `[...]`
                    semi_idx = None
                    depth = 0
                    for k in range(i + 1, close):
                        if tokens[k].kind == "OP":
                            if tokens[k].text in ("(", "[", "<"):
                                depth += 1
                            elif tokens[k].text in (")", "]", ">"):
                                depth -= 1
                            elif tokens[k].text == ";" and depth == 0:
                                semi_idx = k
                                break
                    if semi_idx is not None:
                        elem_toks = trim_tokens(tokens[i + 1 : semi_idx])
                        len_toks = trim_tokens(tokens[semi_idx + 1 : close])
                        is_type_start = bool(elem_toks) and (
                            elem_toks[0].kind == "IDENT"
                            or (elem_toks[0].kind == "OP" and elem_toks[0].text in ("&", "*", "[", "("))
                        )
                        if is_type_start and len_toks:
                            stats.array_types_rewritten += 1
                            out.append(Token("OP", "[", tok.line))
                            out.extend(len_toks)
                            out.append(Token("OP", "]", tok.line))
                            out.extend(elem_toks)
                            i = close + 1
                            continue

        # 8. `.length` -> `.len` (unless file declares a `length:` struct field, to avoid corrupting fields like Stream.length)
        if tok.kind == "OP" and tok.text == ".":
            nxt = next_sig_same_line(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "IDENT" and tokens[nxt].text == "length":
                if not has_length_field:
                    stats.length_to_len += 1
                    out.append(tok)
                    out.append(Token("IDENT", "len", tokens[nxt].line))
                    i = nxt + 1
                    continue
                else:
                    # Still safe for well-known slice variable names `bytes`, `left`, `right`, `slice`, `data`, `name`
                    prv = prev_sig(tokens, i)
                    if prv is not None and tokens[prv].kind == "IDENT" and tokens[prv].text in (
                        "bytes", "left", "right", "slice", "data", "name", "from", "to", "magnitude", "maximum",
                        "ctrlSlice", "slotSlice", "succSlice", "hashes", "controls", "slots",
                    ):
                        stats.length_to_len += 1
                        out.append(tok)
                        out.append(Token("IDENT", "len", tokens[nxt].line))
                        i = nxt + 1
                        continue
                    stats.add_manual("length_field_collision", tokens[nxt].line)

        # 9. Silk postfix deref `ident.*` -> `*ident` (and `&mut ident.*` -> `&mut *ident`)
        if tok.kind == "OP" and tok.text == ".*":
            # Walk back in `out` across simple identifier/field chain `a.b.c`
            k = len(out) - 1
            while k >= 0 and out[k].kind == "WS":
                k -= 1
            end_chain = k + 1
            while k >= 0 and out[k].kind == "IDENT":
                k -= 1
                if k >= 0 and out[k].kind == "OP" and out[k].text == ".":
                    k -= 1
                    continue
                break
            start_chain = k + 1
            if start_chain < end_chain:
                stats.deref_rewrites += 1
                out.insert(start_chain, Token("OP", "*", tok.line))
                i += 1
                continue

        out.append(tok)
        i += 1

    return out


def pass_option_result(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Rewrite Silk Option<T>.some/none/Some/None and Result<T,E>.succeed/fail/Success/Failure to Vel enum syntax."""
    out: List[Token] = []
    n = len(tokens)
    i = 0

    while i < n:
        tok = tokens[i]
        if tok.kind == "IDENT" and tok.text in ("Option", "Result"):
            kind_name = tok.text
            j = i + 1
            # Optional `<...>` generic arguments
            nxt = next_sig_same_line(tokens, j)
            if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text == "<":
                close_ang = find_matching_angle(tokens, nxt)
                if close_ang is None:
                    out.append(tok)
                    i += 1
                    continue
                j = close_ang + 1
            dot = next_sig_same_line(tokens, j)
            if dot is None or not (tokens[dot].kind == "OP" and tokens[dot].text == "."):
                out.append(tok)
                i += 1
                continue
            mem = next_sig_same_line(tokens, dot + 1)
            if mem is None or tokens[mem].kind != "IDENT":
                out.append(tok)
                i += 1
                continue
            member = tokens[mem].text

            # Option.none() / Option<T>.none() / Option<T>.None -> .None
            if kind_name == "Option" and member == "none":
                lp = next_sig_same_line(tokens, mem + 1)
                if lp is not None and tokens[lp].kind == "OP" and tokens[lp].text == "(":
                    rp = find_matching(tokens, lp, "(", ")")
                    if rp is not None and next_sig(tokens, lp + 1) == rp:
                        stats.option_result_rewrites += 1
                        out.append(Token("OP", ".", tok.line))
                        out.append(Token("IDENT", "None", tok.line))
                        i = rp + 1
                        continue
            if kind_name == "Option" and member == "None":
                stats.option_result_rewrites += 1
                out.append(Token("OP", ".", tok.line))
                out.append(Token("IDENT", "None", tok.line))
                i = mem + 1
                continue

            # Option<T>.some(x) -> .Some(x)
            if kind_name == "Option" and member == "some":
                lp = next_sig_same_line(tokens, mem + 1)
                if lp is not None and tokens[lp].kind == "OP" and tokens[lp].text == "(":
                    stats.option_result_rewrites += 1
                    out.append(Token("OP", ".", tok.line))
                    out.append(Token("IDENT", "Some", tok.line))
                    i = lp
                    continue

            # Option<T>.Some { value } or { value: x } -> .Some(value) or .Some(x)
            if kind_name == "Option" and member == "Some":
                lb = next_sig_same_line(tokens, mem + 1)
                if lb is not None and tokens[lb].kind == "OP" and tokens[lb].text == "{":
                    rb = find_matching(tokens, lb, "{", "}")
                    if rb is not None:
                        inner = [t for t in tokens[lb + 1 : rb] if t.kind not in TRIVIA_KINDS]
                        binding = None
                        if len(inner) == 1 and inner[0].kind == "IDENT":
                            binding = inner[0].text
                        elif (
                            len(inner) == 3
                            and inner[0].kind == "IDENT"
                            and inner[1].kind == "OP"
                            and inner[1].text == ":"
                            and inner[2].kind == "IDENT"
                        ):
                            binding = inner[2].text
                        if binding is not None:
                            stats.option_result_rewrites += 1
                            out.extend([
                                Token("OP", ".", tok.line),
                                Token("IDENT", "Some", tok.line),
                                Token("OP", "(", tok.line),
                                Token("IDENT", binding, tok.line),
                                Token("OP", ")", tok.line),
                            ])
                            i = rb + 1
                            continue

            # Result<T, E>.succeed(x) -> .Ok(x)
            if kind_name == "Result" and member == "succeed":
                lp = next_sig_same_line(tokens, mem + 1)
                if lp is not None and tokens[lp].kind == "OP" and tokens[lp].text == "(":
                    stats.option_result_rewrites += 1
                    out.append(Token("OP", ".", tok.line))
                    out.append(Token("IDENT", "Ok", tok.line))
                    i = lp
                    continue

            # Result<T, E>.fail(e) / failResult(e) -> .Err(e)
            if kind_name == "Result" and member in ("fail", "failResult"):
                lp = next_sig_same_line(tokens, mem + 1)
                if lp is not None and tokens[lp].kind == "OP" and tokens[lp].text == "(":
                    stats.option_result_rewrites += 1
                    out.append(Token("OP", ".", tok.line))
                    out.append(Token("IDENT", "Err", tok.line))
                    i = lp
                    continue

            # Result<...>.Success { value[: x] } -> .Ok(x), Failure { error[: e] } -> .Err(e)
            if kind_name == "Result" and member in ("Success", "Succeeded", "Failure", "Failed"):
                vel_var = "Ok" if member in ("Success", "Succeeded") else "Err"
                lb = next_sig_same_line(tokens, mem + 1)
                if lb is not None and tokens[lb].kind == "OP" and tokens[lb].text == "{":
                    rb = find_matching(tokens, lb, "{", "}")
                    if rb is not None:
                        inner = [t for t in tokens[lb + 1 : rb] if t.kind not in TRIVIA_KINDS]
                        binding = None
                        if len(inner) == 1 and inner[0].kind == "IDENT":
                            binding = inner[0].text
                        elif (
                            len(inner) == 3
                            and inner[0].kind == "IDENT"
                            and inner[1].kind == "OP"
                            and inner[1].text == ":"
                            and inner[2].kind == "IDENT"
                        ):
                            binding = inner[2].text
                        if binding is not None:
                            stats.option_result_rewrites += 1
                            out.extend([
                                Token("OP", ".", tok.line),
                                Token("IDENT", vel_var, tok.line),
                                Token("OP", "(", tok.line),
                                Token("IDENT", binding, tok.line),
                                Token("OP", ")", tok.line),
                            ])
                            i = rb + 1
                            continue

        out.append(tok)
        i += 1

    return out


def pass_numeric_ops(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Rewrite Silk numeric constants (`usize.ZERO`), casts (`u32.toUsize`), and bit/wrapping ops recursively."""
    def rewrite_once(toks: List[Token]) -> Tuple[List[Token], bool]:
        out: List[Token] = []
        changed = False
        n = len(toks)
        i = 0

        while i < n:
            tok = toks[i]
            if tok.kind == "IDENT" and tok.text in NUM_TYPES:
                dot = next_sig_same_line(toks, i + 1)
                if dot is not None and toks[dot].kind == "OP" and toks[dot].text == ".":
                    mem = next_sig_same_line(toks, dot + 1)
                    if mem is not None and toks[mem].kind == "IDENT":
                        ty = tok.text
                        op = toks[mem].text

                        # 1. Constants: usize.ZERO / ONE / MAX, u32.MAX, etc.
                        if (ty, op) in NUM_CONST_MAP:
                            after = next_sig_same_line(toks, mem + 1)
                            if after is None or not (toks[after].kind == "OP" and toks[after].text == "("):
                                stats.numeric_rewrites += 1
                                changed = True
                                out.extend(tokenize(NUM_CONST_MAP[(ty, op)]))
                                i = mem + 1
                                continue

                        # 2. Calls: <ty>.<op>(...)
                        lp = next_sig_same_line(toks, mem + 1)
                        if lp is not None and toks[lp].kind == "OP" and toks[lp].text == "(":
                            rp = find_matching(toks, lp, "(", ")")
                            if rp is not None:
                                raw_args = split_top_level_args(toks, lp + 1, rp)
                                args = []
                                for a in raw_args:
                                    ra, a_changed = rewrite_once(a)
                                    if a_changed:
                                        changed = True
                                    args.append(ra)

                                # 2a. Casts: toX / wrappingToX
                                cast_dst = None
                                if op.startswith("to") and op[2:] in CAST_TARGET_MAP:
                                    cast_dst = CAST_TARGET_MAP[op[2:]]
                                elif op.startswith("wrappingTo") and op[10:] in CAST_TARGET_MAP:
                                    cast_dst = CAST_TARGET_MAP[op[10:]]
                                if cast_dst is not None and len(args) == 1:
                                    stats.numeric_rewrites += 1
                                    changed = True
                                    arg_toks = wrap_if_needed(args[0], tok.line)
                                    out.extend([
                                        Token("OP", "(", tok.line),
                                        Token("IDENT", cast_dst, tok.line),
                                        Token("OP", ")", tok.line),
                                    ])
                                    out.extend(arg_toks)
                                    i = rp + 1
                                    continue

                                # 2b. Unary bitNot
                                if op == "bitNot" and len(args) == 1:
                                    stats.numeric_rewrites += 1
                                    changed = True
                                    arg_toks = wrap_if_needed(args[0], tok.line)
                                    out.append(Token("OP", "(", tok.line))
                                    out.append(Token("OP", "~", tok.line))
                                    out.extend(arg_toks)
                                    out.append(Token("OP", ")", tok.line))
                                    i = rp + 1
                                    continue

                                # 2c. Binary ops: bitAnd, bitOr, bitXor, shiftLeft, shiftRight, wrappingAdd/Sub/Mul
                                if op in BINARY_NUM_OP_MAP and len(args) == 2:
                                    sym = BINARY_NUM_OP_MAP[op]
                                    stats.numeric_rewrites += 1
                                    changed = True
                                    lhs = wrap_if_needed(args[0], tok.line)
                                    rhs = wrap_if_needed(args[1], tok.line)
                                    out.append(Token("OP", "(", tok.line))
                                    out.extend(lhs)
                                    out.append(Token("WS", " ", tok.line))
                                    out.append(Token("OP", sym, tok.line))
                                    out.append(Token("WS", " ", tok.line))
                                    out.extend(rhs)
                                    out.append(Token("OP", ")", tok.line))
                                    i = rp + 1
                                    continue

                                # 2d. std.num functions (rotateLeft, trailingZeros, f64.toBits, ...)
                                if (ty, op) in STD_NUM_FN_MAP:
                                    fn_name, arity, cast_u32 = STD_NUM_FN_MAP[(ty, op)]
                                    if len(args) == arity:
                                        stats.numeric_rewrites += 1
                                        stats.std_num_fns_used.add(fn_name)
                                        changed = True
                                        out.append(Token("IDENT", fn_name, tok.line))
                                        out.append(Token("OP", "(", tok.line))
                                        out.extend(trim_tokens(args[0]))
                                        if arity == 2:
                                            out.append(Token("OP", ",", tok.line))
                                            out.append(Token("WS", " ", tok.line))
                                            if cast_u32:
                                                rhs = wrap_if_needed(args[1], tok.line)
                                                if len(rhs) == 1 and rhs[0].kind == "NUMBER":
                                                    out.extend(rhs)
                                                else:
                                                    out.extend([
                                                        Token("OP", "(", tok.line),
                                                        Token("IDENT", "u32", tok.line),
                                                        Token("OP", ")", tok.line),
                                                    ])
                                                    out.extend(rhs)
                                            else:
                                                out.extend(trim_tokens(args[1]))
                                        out.append(Token("OP", ")", tok.line))
                                        i = rp + 1
                                        continue

            out.append(tok)
            i += 1
        return out, changed

    cur = tokens
    for _ in range(8):
        cur, changed = rewrite_once(cur)
        if not changed:
            break
    return cur


def pass_struct_literals(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Rewrite Silk struct literals `TypeName { a: x, b: y }` -> Vel compound literals `(TypeName){ .a = x, .b = y }`."""
    def is_struct_lit_pos(toks: Sequence[Token], idx: int) -> bool:
        prv = prev_sig(toks, idx)
        if prv is None:
            return False
        pt = toks[prv]
        # Expression-start contexts where a struct literal can appear
        if pt.kind == "IDENT" and pt.text in ("return", "move", "run"):
            return True
        if pt.kind == "OP" and pt.text in ("=", ":=", "(", ",", "[", "=>", "?"):
            return True
        return False

    def rewrite_once(toks: List[Token]) -> Tuple[List[Token], bool]:
        out: List[Token] = []
        changed = False
        n = len(toks)
        i = 0

        while i < n:
            tok = toks[i]
            if tok.kind == "IDENT" and tok.text[:1].isupper() and tok.text not in ("Self", "Option", "Result"):
                if is_struct_lit_pos(toks, i):
                    lb = next_sig_same_line(toks, i + 1)
                    if lb is not None and toks[lb].kind == "OP" and toks[lb].text == "{":
                        rb = find_matching(toks, lb, "{", "}")
                        if rb is not None:
                            # Verify every top-level comma item inside `{ ... }` is `field: expr`
                            items = split_top_level_args(toks, lb + 1, rb)
                            valid_fields = bool(items)
                            for item in items:
                                sig = [t for t in item if t.kind not in TRIVIA_KINDS]
                                if len(sig) < 3 or sig[0].kind != "IDENT" or not (sig[1].kind == "OP" and sig[1].text == ":"):
                                    valid_fields = False
                                    break
                            if valid_fields:
                                # Rewrite inner tokens (preserve whitespace/newlines, replace each field's `name:` -> `.name =`)
                                stats.struct_literals_rewritten += 1
                                changed = True
                                out.extend([
                                    Token("OP", "(", tok.line),
                                    tok,
                                    Token("OP", ")", tok.line),
                                    Token("OP", "{", toks[lb].line),
                                ])
                                # Walk inside lb+1..rb at depth 0, converting each field's `ident` + `:` -> `.ident =`
                                inner_tokens = list(toks[lb + 1 : rb])
                                # First recursively transform nested struct literals inside field values
                                inner_tokens, _ = rewrite_once(inner_tokens)
                                p = b = c = 0
                                expecting_field = True
                                k = 0
                                while k < len(inner_tokens):
                                    it = inner_tokens[k]
                                    if p == 0 and b == 0 and c == 0 and expecting_field and it.kind == "IDENT":
                                        colon = next_sig_same_line(inner_tokens, k + 1)
                                        if colon is not None and inner_tokens[colon].kind == "OP" and inner_tokens[colon].text == ":":
                                            out.append(Token("OP", ".", it.line))
                                            out.append(it)
                                            out.append(Token("WS", " ", it.line))
                                            out.append(Token("OP", "=", inner_tokens[colon].line))
                                            expecting_field = False
                                            k = colon + 1
                                            continue
                                    if it.kind == "OP":
                                        if it.text == "(":
                                            p += 1
                                        elif it.text == ")":
                                            p -= 1
                                        elif it.text == "[":
                                            b += 1
                                        elif it.text == "]":
                                            b -= 1
                                        elif it.text == "{":
                                            c += 1
                                        elif it.text == "}":
                                            c -= 1
                                        elif it.text == "," and p == 0 and b == 0 and c == 0:
                                            expecting_field = True
                                    out.append(it)
                                    k += 1
                                out.append(toks[rb])
                                i = rb + 1
                                continue

            out.append(tok)
            i += 1
        return out, changed

    cur = tokens
    for _ in range(4):
        cur, changed = rewrite_once(cur)
        if not changed:
            break
    return cur


def pass_let_bindings(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Rewrite Silk `let [mut] x [: T] = expr` into Vel declarations."""
    out: List[Token] = []
    n = len(tokens)
    i = 0

    while i < n:
        tok = tokens[i]
        if tok.kind == "IDENT" and tok.text == "let":
            prv = prev_sig(tokens, i)
            if prv is not None and tokens[prv].kind == "IDENT" and tokens[prv].text in ("if", "while"):
                out.append(tok)
                i += 1
                continue

            cur = next_sig_same_line(tokens, i + 1)
            if cur is None:
                out.append(tok)
                i += 1
                continue

            is_mut = False
            if tokens[cur].kind == "IDENT" and tokens[cur].text == "mut":
                is_mut = True
                cur = next_sig_same_line(tokens, cur + 1)

            if cur is None or tokens[cur].kind != "IDENT":
                out.append(tok)
                i += 1
                continue

            name_idx = cur
            after_name = next_sig_same_line(tokens, name_idx + 1)
            if after_name is None:
                out.append(tok)
                i += 1
                continue

            if tokens[after_name].kind == "OP" and tokens[after_name].text == "=":
                stats.let_bindings += 1
                if not is_mut:
                    out.append(Token("IDENT", "const", tok.line))
                    out.append(Token("WS", " ", tok.line))
                out.append(tokens[name_idx])
                out.append(Token("WS", " ", tok.line))
                out.append(Token("OP", ":=", tokens[after_name].line))
                i = after_name + 1
                continue

            if tokens[after_name].kind == "OP" and tokens[after_name].text == ":":
                stats.let_bindings += 1
                if not is_mut:
                    out.append(Token("IDENT", "const", tok.line))
                    out.append(Token("WS", " ", tok.line))
                out.append(tokens[name_idx])
                i = name_idx + 1
                continue

        out.append(tok)
        i += 1

    return out


def pass_if_while_parens(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Wrap Silk `if cond {` / `while cond {` conditions in `(...)`."""
    out: List[Token] = []
    n = len(tokens)
    i = 0

    while i < n:
        tok = tokens[i]
        if tok.kind == "IDENT" and tok.text in ("if", "while"):
            prv = prev_sig(tokens, i)
            if tok.text == "if" and prv is not None and tokens[prv].kind == "IDENT" and tokens[prv].text == "static":
                out.append(tok)
                i += 1
                continue
            nxt = next_sig(tokens, i + 1)
            if nxt is None or (tokens[nxt].kind == "IDENT" and tokens[nxt].text == "let"):
                out.append(tok)
                i += 1
                continue

            p = b = 0
            brace_idx = None
            k = nxt
            while k < n:
                t = tokens[k]
                if t.kind == "OP":
                    if t.text == "(":
                        p += 1
                    elif t.text == ")":
                        p -= 1
                    elif t.text == "[":
                        b += 1
                    elif t.text == "]":
                        b -= 1
                    elif t.text == "{" and p == 0 and b == 0:
                        brace_idx = k
                        break
                    elif t.text == ";" and p == 0 and b == 0:
                        break
                k += 1

            if brace_idx is not None:
                cond_slice = tokens[nxt:brace_idx]
                cond_sig = [t for t in cond_slice if t.kind not in TRIVIA_KINDS]
                already_wrapped = False
                if (
                    cond_sig
                    and cond_sig[0].kind == "OP"
                    and cond_sig[0].text == "("
                    and cond_sig[-1].kind == "OP"
                    and cond_sig[-1].text == ")"
                ):
                    depth = 0
                    already_wrapped = True
                    for idx_c, tc in enumerate(cond_sig):
                        if tc.kind == "OP" and tc.text == "(":
                            depth += 1
                        elif tc.kind == "OP" and tc.text == ")":
                            depth -= 1
                            if depth == 0 and idx_c != len(cond_sig) - 1:
                                already_wrapped = False
                                break

                if not already_wrapped and cond_sig:
                    stats.if_while_parens += 1
                    last_sig_pos = brace_idx - 1
                    while last_sig_pos >= nxt and tokens[last_sig_pos].kind in TRIVIA_KINDS:
                        last_sig_pos -= 1
                    out.append(tok)
                    out.append(Token("WS", " ", tok.line))
                    out.append(Token("OP", "(", tok.line))
                    out.extend(tokens[nxt : last_sig_pos + 1])
                    out.append(Token("OP", ")", tokens[last_sig_pos].line))
                    out.extend(tokens[last_sig_pos + 1 : brace_idx])
                    i = brace_idx
                    continue

        out.append(tok)
        i += 1

    return out


def pass_match_commas_and_semicolons(tokens: List[Token], stats: TransformStats) -> List[Token]:
    """Add trailing `;` to struct/enum definitions, commas between match arms, and statement semicolons."""
    brace_kind: Dict[int, str] = {}
    brace_pair: Dict[int, int] = {}
    stack: List[Tuple[int, str]] = []

    for i, tok in enumerate(tokens):
        if tok.kind == "OP" and tok.text == "{":
            kind = "other"
            p = prev_sig(tokens, i)
            if p is not None:
                # Check for compound literal `(Type){ ... }` first!
                if tokens[p].kind == "OP" and tokens[p].text == ")":
                    # Find matching `(`
                    lp = p
                    pd = 0
                    while lp >= 0:
                        if tokens[lp].kind == "OP" and tokens[lp].text == ")":
                            pd += 1
                        elif tokens[lp].kind == "OP" and tokens[lp].text == "(":
                            pd -= 1
                            if pd == 0:
                                break
                        lp -= 1
                    before_lp = prev_sig(tokens, lp) if lp >= 0 else None
                    # If preceded by `return`, `=`, `:=`, `(`, `,`, `=>`, etc., and NOT `if`/`while`/`for`/`fn`
                    if before_lp is not None and (
                        (tokens[before_lp].kind == "OP" and tokens[before_lp].text in ("=", ":=", "(", ",", "[", "=>"))
                        or (tokens[before_lp].kind == "IDENT" and tokens[before_lp].text in ("return",))
                    ):
                        kind = "struct_lit"
                        brace_kind[i] = kind
                        stack.append((i, kind))
                        continue

                scan = p
                header_kw = None
                paren_d = 0
                ang_d = 0
                steps = 0
                while scan is not None and steps < 60:
                    st = tokens[scan]
                    if st.kind == "OP":
                        if st.text == ")":
                            paren_d += 1
                        elif st.text == "(":
                            paren_d -= 1
                        elif st.text == ">":
                            ang_d += 1
                        elif st.text == "<":
                            ang_d -= 1
                        elif paren_d == 0 and ang_d == 0 and st.text in ("{", "}", ";", "=>", "=", ","):
                            if st.text == "=>":
                                header_kw = "match_arm_block"
                            break
                    elif st.kind == "IDENT" and paren_d == 0 and ang_d == 0:
                        if st.text in ("struct", "enum", "union"):
                            header_kw = "struct_enum"
                            break
                        if st.text == "match":
                            header_kw = "match"
                            break
                        if st.text in ("fn", "if", "else", "while", "for", "unsafe", "effect", "test"):
                            header_kw = "code"
                            break
                        if st.text in ("impl", "interface", "import"):
                            header_kw = st.text
                            break
                    scan = prev_sig(tokens, scan)
                    steps += 1

                if header_kw == "struct_enum":
                    kind = "struct_enum"
                elif header_kw == "match":
                    kind = "match"
                elif header_kw in ("code", "match_arm_block"):
                    kind = "code"
                elif header_kw in ("impl", "interface", "import"):
                    kind = header_kw
                else:
                    if stack and stack[-1][1] == "code":
                        if tokens[p].kind == "IDENT" and tokens[p].text[:1].isupper():
                            kind = "struct_lit"
                        else:
                            kind = "code"
            brace_kind[i] = kind
            stack.append((i, kind))
        elif tok.kind == "OP" and tok.text == "}":
            if stack:
                open_i, _ = stack.pop()
                brace_pair[open_i] = i
                brace_pair[i] = open_i

    insert_after: Dict[int, str] = {}

    # 1. Trailing `;` after `struct` / `enum` definitions
    for open_i, kind in brace_kind.items():
        if kind == "struct_enum" and open_i in brace_pair:
            close_i = brace_pair[open_i]
            nxt = next_sig(tokens, close_i + 1)
            if nxt is None or not (tokens[nxt].kind == "OP" and tokens[nxt].text == ";"):
                insert_after[close_i] = ";"
                stats.semicolons_added += 1

    # 2. Commas between arms inside `match { ... }`
    for open_i, kind in brace_kind.items():
        if kind != "match" or open_i not in brace_pair:
            continue
        close_i = brace_pair[open_i]
        k = open_i + 1
        while k < close_i:
            if tokens[k].kind == "OP" and tokens[k].text == "{" and k in brace_pair:
                k = brace_pair[k] + 1
                continue
            if tokens[k].kind == "OP" and tokens[k].text == "=>":
                arm_start = next_sig(tokens, k + 1)
                if arm_start is None or arm_start >= close_i:
                    break
                if tokens[arm_start].kind == "OP" and tokens[arm_start].text == "{" and arm_start in brace_pair:
                    arm_end = brace_pair[arm_start]
                else:
                    p = b = c = 0
                    m = arm_start
                    arm_end = arm_start
                    while m < close_i:
                        tm = tokens[m]
                        if tm.kind == "OP":
                            if tm.text == "(":
                                p += 1
                            elif tm.text == ")":
                                p -= 1
                            elif tm.text == "[":
                                b += 1
                            elif tm.text == "]":
                                b -= 1
                            elif tm.text == "{":
                                c += 1
                            elif tm.text == "}":
                                c -= 1
                            elif tm.text == "," and p == 0 and b == 0 and c == 0:
                                arm_end = m
                                break
                        elif tm.kind == "NEWLINE" and p == 0 and b == 0 and c == 0:
                            break
                        if tm.kind not in TRIVIA_KINDS:
                            arm_end = m
                        m += 1
                if not (tokens[arm_end].kind == "OP" and tokens[arm_end].text == ","):
                    nxt = next_sig(tokens, arm_end + 1)
                    if nxt is None or not (tokens[nxt].kind == "OP" and tokens[nxt].text == ","):
                        insert_after[arm_end] = ","
                        stats.match_commas += 1
                k = arm_end + 1
                continue
            k += 1

    # 3. Statement semicolons inside `code` blocks
    CONTINUATION_END_OPS = {
        "+", "-", "*", "/", "%", "&", "|", "^", "&&", "||",
        "==", "!=", "<", ">", "<=", ">=", "<<", ">>", "=", ":=",
        "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=",
        ",", ".", "->", "=>", "|>", ":", "?", "{", ";", "(", "[",
    }
    CONTINUATION_START_OPS = {
        "+", "-", "*", "/", "%", "&&", "||", "==", "!=", "<=", ">=",
        "|>", ".", "?", ":", ")", "]", ",",
    }

    block_stack: List[Tuple[int, str]] = []
    paren_depth = 0
    bracket_depth = 0
    for i, tok in enumerate(tokens):
        closed_kind: Optional[str] = None
        if tok.kind == "OP":
            if tok.text == "{":
                block_stack.append((i, brace_kind.get(i, "other")))
            elif tok.text == "}":
                if block_stack:
                    _, closed_kind = block_stack.pop()
            elif tok.text == "(":
                paren_depth += 1
            elif tok.text == ")":
                paren_depth = max(0, paren_depth - 1)
            elif tok.text == "[":
                bracket_depth += 1
            elif tok.text == "]":
                bracket_depth = max(0, bracket_depth - 1)

        if paren_depth != 0 or bracket_depth != 0:
            continue

        is_stmt_boundary = False
        boundary_token = None
        if tok.kind == "NEWLINE":
            in_code = bool(block_stack) and block_stack[-1][1] == "code"
            if in_code:
                j = i - 1
                while j >= 0 and tokens[j].kind in ("WS", "LINE_COMMENT", "BLOCK_COMMENT"):
                    j -= 1
                if j >= 0 and tokens[j].kind != "NEWLINE":
                    is_stmt_boundary = True
                    boundary_token = j
        elif tok.kind == "OP" and tok.text == "}" and closed_kind == "code":
            # Only for closing an inline `code` block like `if (x) { return true }`!
            j = i - 1
            while j >= 0 and tokens[j].kind in ("WS", "BLOCK_COMMENT"):
                j -= 1
            if j >= 0 and tokens[j].kind not in ("NEWLINE", "LINE_COMMENT"):
                if not (tokens[j].kind == "OP" and tokens[j].text in ("{", ";", "}")):
                    is_stmt_boundary = True
                    boundary_token = j

        if not is_stmt_boundary or boundary_token is None:
            continue
        if boundary_token in insert_after:
            continue

        last = tokens[boundary_token]
        if last.kind == "OP":
            if last.text in CONTINUATION_END_OPS:
                continue
            if last.text == "}":
                open_b = brace_pair.get(boundary_token)
                if open_b is not None and brace_kind.get(open_b) in ("match", "struct_lit"):
                    nxt = next_sig(tokens, i + 1)
                    if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text == ";":
                        continue
                    insert_after[boundary_token] = ";"
                    stats.semicolons_added += 1
                continue
        if last.kind == "IDENT" and last.text in ("else", "mut", "const", "pub", "in"):
            continue

        nxt = next_sig(tokens, i + 1) if tok.kind == "NEWLINE" else None
        if nxt is not None:
            nt = tokens[nxt]
            if nt.kind == "OP" and nt.text in CONTINUATION_START_OPS:
                continue
            if nt.kind == "OP" and nt.text == "{":
                continue

        insert_after[boundary_token] = ";"
        stats.semicolons_added += 1

    out: List[Token] = []
    for i, tok in enumerate(tokens):
        out.append(tok)
        if i in insert_after:
            out.append(Token("OP", insert_after[i], tok.line))
    return out


def collect_manual_checklist(tokens: Sequence[Token], stats: TransformStats) -> None:
    """Scan translated tokens (ignoring comments/strings) and record remaining manual spots."""
    n = len(tokens)
    for i, tok in enumerate(tokens):
        if tok.kind in TRIVIA_KINDS or tok.kind in ("STR", "BYTE_STR", "CHAR"):
            if tok.kind == "LINE_COMMENT" and "TODO(silk->vel)" in tok.text:
                stats.add_manual("todo_imports", tok.line)
            continue

        # Multi-error `! A | B`
        if tok.kind == "OP" and tok.text == "!":
            prv = prev_sig(tokens, i)
            if prv is not None and (
                (tokens[prv].kind == "IDENT" and tokens[prv].text not in ("return", "if", "while"))
                or (tokens[prv].kind == "OP" and tokens[prv].text in (")", ">", "]"))
            ):
                k = i + 1
                while k < n and not (tokens[k].kind == "OP" and tokens[k].text in ("{", "?", ";")):
                    if tokens[k].kind == "OP" and tokens[k].text == "|":
                        stats.add_manual("multi_error_union", tok.line)
                        break
                    k += 1

        # Allocator effect `? &mut Allocator` or `OutOfMemoryError`
        if tok.kind == "IDENT" and tok.text in ("Allocator", "OutOfMemoryError"):
            stats.add_manual("allocator_effect_to_allocref", tok.line)

        # `effect fn`
        if tok.kind == "IDENT" and tok.text == "effect":
            nxt = next_sig(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "IDENT" and tokens[nxt].text == "fn":
                stats.add_manual("effect_fn_review", tok.line)

        # `if let` / `while let`
        if tok.kind == "IDENT" and tok.text in ("if", "while"):
            nxt = next_sig(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "IDENT" and tokens[nxt].text == "let":
                stats.add_manual("if_or_while_let", tok.line)

        # Silk `List<T>.` / `Bytes.` / `Slice.`
        if tok.kind == "IDENT" and tok.text in ("List", "Bytes", "Slice"):
            nxt = next_sig_same_line(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text in ("<", "."):
                stats.add_manual("silk_collections_api", tok.line)

        # `drop expr`
        if tok.kind == "IDENT" and tok.text == "drop":
            prv = prev_sig(tokens, i)
            if prv is None or not (tokens[prv].kind == "IDENT" and tokens[prv].text == "fn"):
                stats.add_manual("silk_drop_stmt", tok.line)

        # `Intrinsic.` / `Pointer.`
        if tok.kind == "IDENT" and tok.text in ("Intrinsic", "Pointer"):
            nxt = next_sig_same_line(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text == ".":
                stats.add_manual("silk_intrinsic_or_pointer", tok.line)

        # `return match` yielding string literals (Stage 0 Vel requires `match ... { A => { return "..."; }, }` for 16-byte str)
        if tok.kind == "IDENT" and tok.text == "return":
            nxt = next_sig_same_line(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "IDENT" and tokens[nxt].text == "match":
                # Find `{` of match block
                k = nxt + 1
                while k < n and not (tokens[k].kind == "OP" and tokens[k].text == "{"):
                    k += 1
                if k < n:
                    rb = find_matching(tokens, k, "{", "}")
                    if rb is not None:
                        m = k + 1
                        while m < rb:
                            if tokens[m].kind == "OP" and tokens[m].text == "=>":
                                arm = next_sig(tokens, m + 1)
                                if arm is not None and tokens[arm].kind == "STR":
                                    stats.add_manual("match_expr_str_return", tok.line)
                                    break
                            m += 1

        # Remaining unconverted Silk struct literals `TypeName { ... }` (excluding fn return types / decl headers)
        if tok.kind == "IDENT" and tok.text[:1].isupper() and tok.text not in ("Self", "Option", "Result"):
            nxt = next_sig_same_line(tokens, i + 1)
            if nxt is not None and tokens[nxt].kind == "OP" and tokens[nxt].text == "{":
                prv = prev_sig(tokens, i)
                is_header = prv is not None and (
                    (tokens[prv].kind == "IDENT" and tokens[prv].text in ("struct", "enum", "impl", "for", "interface", "mut", "import"))
                    or (tokens[prv].kind == "OP" and tokens[prv].text in ("->", "!", "?", "|", "&", "."))
                )
                if not is_header:
                    stats.add_manual("silk_struct_literal", tok.line)


def translate_silk_to_vel(src: str, snake_imports: bool = True) -> Tuple[str, TransformStats]:
    """Run all deterministic Silk -> Vel passes on `src` and return `(vel_src, stats)`."""
    stats = TransformStats()
    tokens = tokenize(src)
    has_length_field = detect_struct_length_field(tokens)

    tokens = pass_imports(tokens, stats, snake_imports=snake_imports)
    tokens = pass_strip_impl_copy(tokens, stats)
    tokens = pass_basic_tokens(tokens, stats, has_length_field=has_length_field)
    tokens = pass_option_result(tokens, stats)
    tokens = pass_numeric_ops(tokens, stats)
    tokens = pass_struct_literals(tokens, stats)
    tokens = pass_let_bindings(tokens, stats)
    tokens = pass_if_while_parens(tokens, stats)
    tokens = pass_match_commas_and_semicolons(tokens, stats)

    # Insert exact `import std.num { ... }` after file-level `//!` comments (never after `///` item docs!)
    if stats.std_num_fns_used:
        ins_at = 0
        while ins_at < len(tokens):
            tk = tokens[ins_at]
            if tk.kind in ("WS", "NEWLINE"):
                ins_at += 1
            elif tk.kind == "LINE_COMMENT" and tk.text.startswith("//!"):
                ins_at += 1
            elif tk.kind == "BLOCK_COMMENT":
                ins_at += 1
            else:
                break
        syms = ", ".join(sorted(stats.std_num_fns_used))
        imp_toks = tokenize(f"import std.num {{ {syms} }}\n")
        tokens = tokens[:ins_at] + imp_toks + tokens[ins_at:]

    collect_manual_checklist(tokens, stats)
    return detokenize(tokens), stats


def format_checklist(label: str, stats: TransformStats) -> str:
    lines = [
        f"=== {label} ===",
        (
            f"  Rewrites ({stats.total_rewrites()}): "
            f"imports={stats.imports_rewritten}/{stats.imports_dropped}drop, "
            f"b\"\"={stats.byte_strings}, let={stats.let_bindings}, "
            f"union->enum={stats.unions_to_enums}, svc->iface={stats.services_to_interfaces}, "
            f"Copy={stats.impl_copy_stripped}, move={stats.moves_stripped}, "
            f"Opt/Res={stats.option_result_rewrites}, num={stats.numeric_rewrites}, "
            f"structLit={stats.struct_literals_rewritten}, "
            f"if/while()={stats.if_while_parens}, semi={stats.semicolons_added}, "
            f"match,={stats.match_commas}"
        ),
    ]
    if not stats.manual_spots:
        lines.append("  Manual checklist: NONE (clean mechanical pass!)")
    else:
        lines.append("  Manual checklist:")
        descriptions = {
            "multi_error_union": "Multi-error `! A | B` -> unify into single Vel error enum",
            "allocator_effect_to_allocref": "`? &mut Allocator` / `OutOfMemoryError` -> `AllocRef` + `Result<..., AllocError>`",
            "effect_fn_review": "`effect fn` -> plain `fn` if allocator-only",
            "if_or_while_let": "`if let` / `while let` -> rewrite to `match`",
            "silk_collections_api": "`List<T>.` / `Bytes.` / `Slice.` -> `Vec<T>` / `ByteBuf` / `&[T]` methods",
            "silk_struct_literal": "`Type { f: v }` -> `{ .f = v }` or `(Type){ .f = v }`",
            "silk_drop_stmt": "`drop x` -> remove (Vel uses automatic NLL Drop)",
            "silk_intrinsic_or_pointer": "`Intrinsic.` / `Pointer.` -> raw pointers / `std.encoding.endian`",
            "todo_imports": "`TODO(silk->vel)` unmapped imports",
            "length_field_collision": "`.length` kept due to struct `length:` field (check slice vs field)",
            "match_expr_str_return": "`return match` yielding `str` -> rewrite arms to `match { A => { return \"...\"; }, }` (Stage 0 fat-ptr match caveat)",
        }
        for cat in sorted(stats.manual_spots.keys()):
            lns = stats.manual_spots[cat]
            sample = ", ".join(str(x) for x in lns[:6])
            if len(lns) > 6:
                sample += f", ... (+{len(lns) - 6} more)"
            desc = descriptions.get(cat, cat)
            lines.append(f"    - [{len(lns):>3}] {desc} (lines: {sample})")
    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Built-in self-test
# ---------------------------------------------------------------------------

def run_self_test() -> int:
    sample = '''//! Doc comment mentioning let mut x = b"keep" and Option<u32>.some(1) and usize.ZERO
/* Block comment: union Foo, service Bar, impl Copy for Baz {} */
import silk.core.option { Option }
import silk.core.ownership { Copy }
import silk.num.usize
import silk.num.u64
import silk.collections.list { List }
import semantic.Target { Target }

/// An expression enum.
pub union Expr {
  Lit { val: u64 },
}

pub service Logger {
  fn log(self: &mut Self, msg: &[u8]) -> ()
}

pub struct Pair {
  pub a: u32,
  pub b: [u8; 32],
}

impl Copy for Pair {}

fn makePair(a: u32) -> Pair {
  return Pair { a: a, b: [0; 32] }
}

fn demo(bytes: &[u8], x: u32) -> Option<usize> {
  // comment: let y = b"untouched"
  let msg = "literal containing let mut z = b\\"raw\\" and usize.ONE"
  let tag = b"hello"
  let mut i = usize.ZERO
  let n: usize = bytes.length
  while i < n {
    let v = u64.bitOr(u64.shiftLeft(u32.toU64(x), 8), u64.rotateLeft(1, 13))
    if i == usize.MAX {
      return Option<usize>.none()
    }
    i = i + usize.ONE
  }
  return Option<usize>.some(move i)
}

fn retUnit(p: &mut u32) -> () {
  if p.* == 0 { return () }
  return ()
}
'''
    vel, stats = translate_silk_to_vel(sample)

    # Verify comments & string literals were NEVER modified
    assert '//! Doc comment mentioning let mut x = b"keep" and Option<u32>.some(1) and usize.ZERO' in vel
    assert '/* Block comment: union Foo, service Bar, impl Copy for Baz {} */' in vel
    assert '// comment: let y = b"untouched"' in vel
    assert 'const msg := "literal containing let mut z = b\\"raw\\" and usize.ONE";' in vel

    # Verify core rewrites
    assert "import silk.core.option" not in vel
    assert "import silk.core.ownership" not in vel
    assert "import std.collections.vec { Vec }" in vel
    assert "import semantic.target { Target }" in vel
    assert "import std.num { rotl64 }\n" in vel
    assert vel.index("import std.num { rotl64 }") < vel.index("/// An expression enum.")
    assert "pub enum Expr {" in vel
    assert "pub interface Logger {" in vel
    assert "impl Copy for Pair" not in vel
    assert "pub b: [32]u8," in vel
    assert "return (Pair){ .a = a, .b = [0; 32] };" in vel
    assert 'const tag := "hello";' in vel
    assert "i := (usize)0;" in vel
    assert "const n: usize = bytes.len;" in vel
    assert "while (i < n) {" in vel
    assert "if (i == ~(usize)0) {" in vel
    assert "return .None;" in vel
    assert "return .Some(i);" in vel
    assert "(((u64)x << 8) | rotl64(1, 13))" in vel
    assert "fn retUnit(p: &mut u32) {" in vel
    assert "if (*p == 0) { return; }" in vel
    assert "};" in vel
    assert stats.total_rewrites() > 30

    print(f"silk_to_vel.py self-test PASSED ({stats.total_rewrites()} rewrites verified)")
    return 0


# ---------------------------------------------------------------------------
# CLI entrypoint
# ---------------------------------------------------------------------------

def main(argv: Sequence[str]) -> int:
    parser = argparse.ArgumentParser(description="Mechanical Silk -> Vel pre-translator.")
    parser.add_argument("input", nargs="?", help="Input .silk file or directory")
    parser.add_argument("-o", "--output", help="Output .vel file or directory (default: stdout for single file)")
    parser.add_argument("--no-snake-imports", action="store_true", help="Do not snake_case project module imports")
    parser.add_argument("--dry-run", action="store_true", help="Run translation & print checklist without writing files")
    parser.add_argument("--quiet", action="store_true", help="Suppress checklist output")
    parser.add_argument("--self-test", action="store_true", help="Run built-in unit self-test and exit")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_test()

    if not args.input:
        parser.error("input file or directory is required (or pass --self-test)")

    in_path = Path(args.input)
    if not in_path.exists():
        print(f"error: path does not exist: {in_path}", file=sys.stderr)
        return 1

    snake_imports = not args.no_snake_imports

    if in_path.is_file():
        src = in_path.read_text(encoding="utf-8")
        vel, stats = translate_silk_to_vel(src, snake_imports=snake_imports)
        if not args.dry_run:
            if args.output:
                out_path = Path(args.output)
                out_path.parent.mkdir(parents=True, exist_ok=True)
                out_path.write_text(vel, encoding="utf-8")
            else:
                sys.stdout.write(vel)
        if not args.quiet:
            print(format_checklist(str(in_path), stats), file=sys.stderr)
        return 0

    # Directory mode
    if not args.output and not args.dry_run:
        parser.error("-o/--output directory is required when input is a directory (or pass --dry-run)")

    silk_files = sorted(in_path.rglob("*.silk"))
    if not silk_files:
        print(f"warning: no .silk files found under {in_path}", file=sys.stderr)
        return 0

    total_files = 0
    total_lines = 0
    total_rewrites = 0
    out_root = Path(args.output) if args.output else None

    for sf in silk_files:
        rel = sf.relative_to(in_path)
        out_name = camel_to_snake(sf.stem) + ".vel"
        src = sf.read_text(encoding="utf-8")
        vel, stats = translate_silk_to_vel(src, snake_imports=snake_imports)
        total_files += 1
        total_lines += src.count("\n") + 1
        total_rewrites += stats.total_rewrites()

        if not args.dry_run and out_root is not None:
            dest = out_root / rel.parent / out_name
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_text(vel, encoding="utf-8")
        if not args.quiet:
            print(format_checklist(str(rel), stats), file=sys.stderr)

    if not args.quiet:
        print(
            f"\nSummary: {total_files} files, {total_lines} lines, {total_rewrites} mechanical rewrites.",
            file=sys.stderr,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
