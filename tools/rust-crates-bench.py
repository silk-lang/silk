#!/usr/bin/env python3
"""Differential parity, baseline validation, and compile-time benchmark harness
for real, unmodified upstream Rust crates compiled by `silk rustc` vs `rustc`.

Modes:
  --mode=rustc-baseline  Verify every crate rlib, exhaustive differential driver,
                         self-contained upstream #[test] suite, and negative
                         compile-fail case under /opt/cargo/bin/rustc (-O0 & -O2).
  --mode=parity          Compare rustc, `silk rustc --backend=direct`, and
                         `silk rustc --backend=llvm` at -O0 and -O2 across all
                         crates, drivers, upstream #[test]s, and compile-fail tests.
  --mode=bench           Measure cold (--no-cache with pre-warmed sysroot) and
                         warm (--cache-dir) compile times plus rustc / silk
                         speedup ratios across Tier 1, Tier 2, and Stretch crates.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time
from typing import Callable, Dict, List, Optional, Sequence, Tuple


REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CRATES_DIR = REPO_ROOT / "build" / "rust-crates"
DEFAULT_RUSTC = Path(os.environ.get("RUSTC_BIN", "/opt/cargo/bin/rustc"))
DEFAULT_SILK = Path(os.environ.get("SILK_BIN", REPO_ROOT / "build" / "release" / "silk"))


@dataclass(frozen=True)
class UpstreamTestSpec:
    rel_path: str  # relative to crate root (or lib src for lib unit tests)
    is_lib_tests: bool = False
    cwd_crate_root: bool = False
    needs_once_cell_example: bool = False
    label: str = ""


@dataclass(frozen=True)
class CrateSpec:
    name: str
    tier: str  # "tier1", "tier2", "stretch"
    repo_url: str
    pinned_commit: str
    pinned_note: str
    crate_name: str
    crate_dir: str  # relative to build/rust-crates
    lib_src: str  # relative to crate_dir
    edition: str
    features: Tuple[str, ...] = ()
    deps: Tuple[str, ...] = ()
    extra_rlib_flags: Tuple[str, ...] = ()
    simd_rlib_flags: Tuple[str, ...] = ()
    upstream_tests: Tuple[UpstreamTestSpec, ...] = ()
    driver_edition: str = "2021"
    driver_code: str = ""


# ==============================================================================
# Exhaustive Differential Drivers (a) for All 18 Crates
# ==============================================================================

DRIVER_CFG_IF = r"""
use cfg_if::cfg_if;

cfg_if! {
    if #[cfg(feature = "nonexistent_x")] {
        const MODE_CODE: i32 = -1;
        fn branch_name() -> &'static str { "bad" }
    } else if #[cfg(all(target_endian = "little", any(target_pointer_width = "32", target_pointer_width = "64")))] {
        const MODE_CODE: i32 = 42;
        fn branch_name() -> &'static str { "little-32-or-64" }
    } else {
        const MODE_CODE: i32 = 99;
        fn branch_name() -> &'static str { "fallback" }
    }
}

cfg_if! {
    if #[cfg(not(target_arch = "wasm32"))] {
        mod inner_cfg {
            pub const VAL: u64 = 0xCAFE_BABE;
            pub fn compute(x: u64) -> u64 { x.wrapping_mul(3).wrapping_add(VAL) }
        }
    } else {
        mod inner_cfg {
            pub const VAL: u64 = 1;
            pub fn compute(x: u64) -> u64 { x }
        }
    }
}

cfg_if! {
    if #[cfg(any(unix, windows))] {
        fn has_os_family() -> bool { true }
    } else {
        fn has_os_family() -> bool { false }
    }
}

fn main() {
    println!("cfg-if:mode={},name={},os={},val={},comp={}",
        MODE_CODE, branch_name(), has_os_family(), inner_cfg::VAL, inner_cfg::compute(17));
}
"""

DRIVER_FNV = r"""
use core::hash::Hasher;
use fnv::{fnv_hash, FnvBuildHasher, FnvHashMap, FnvHashSet, FnvHasher};

const CONST_EMPTY: u64 = fnv_hash(b"");
const CONST_HELLO: u64 = fnv_hash(b"hello world");
const CONST_NUL: u64 = fnv_hash(b"\x00\xff\x80\x01");

fn main() {
    let mut h1 = FnvHasher::default();
    h1.write(b"");
    let d_empty = h1.finish();

    let mut h2 = FnvHasher::default();
    h2.write(b"hello ");
    h2.write(b"world");
    let d_split = h2.finish();

    let mut h3 = FnvHasher::with_key(0x1234_5678_9ABC_DEF0);
    h3.write(b"abc\x00\xff");
    let d_keyed = h3.finish();

    let h4 = h3.clone();
    assert_eq!(h3.finish(), h4.finish());

    let mut map: FnvHashMap<u32, &str> = FnvHashMap::with_capacity_and_hasher(16, FnvBuildHasher::default());
    map.insert(10, "ten");
    map.insert(2, "two");
    map.insert(99, "ninety-nine");
    map.insert(2, "TWO");
    let mut entries: Vec<(u32, &str)> = map.iter().map(|(&k, &v)| (k, v)).collect();
    entries.sort_by_key(|e| e.0);

    let mut set: FnvHashSet<&str> = FnvHashSet::default();
    for s in ["alpha", "beta", "gamma", "beta"] {
        set.insert(s);
    }
    let mut s_items: Vec<&str> = set.iter().copied().collect();
    s_items.sort();

    println!("fnv:const=({:#018x},{:#018x},{:#018x})", CONST_EMPTY, CONST_HELLO, CONST_NUL);
    println!("fnv:runtime=({:#018x},{:#018x},{:#018x})", d_empty, d_split, d_keyed);
    println!("fnv:map={:?},set={:?}", entries, s_items);
    assert_eq!(CONST_EMPTY, d_empty);
    assert_eq!(CONST_HELLO, d_split);
}
"""

DRIVER_ITOA = r"""
use itoa::{Buffer, Integer};

fn main() {
    let mut buf = Buffer::new();
    let mut out = String::new();

    macro_rules! check_vals {
        ($ty:ty, [$($v:expr),* $(,)?]) => {{
            out.push_str(stringify!($ty));
            out.push_str(":");
            out.push_str(&format!("max_len={}", <$ty as Integer>::MAX_STR_LEN));
            $(
                let val: $ty = $v;
                let s = buf.format(val);
                out.push(' ');
                out.push_str(s);
            )*
            out.push('\n');
        }};
    }

    check_vals!(i8, [i8::MIN, -100, -10, -1, 0, 1, 10, 100, i8::MAX]);
    check_vals!(u8, [0, 1, 9, 10, 99, 100, 254, u8::MAX]);
    check_vals!(i16, [i16::MIN, i16::MIN + 1, -1000, -1, 0, 1, 9999, i16::MAX]);
    check_vals!(u16, [0, 1, 100, 10000, 65534, u16::MAX]);
    check_vals!(i32, [i32::MIN, -1_000_000_000, -1, 0, 1, 123_456_789, i32::MAX]);
    check_vals!(u32, [0, 1, 999_999_999, 4_294_967_294, u32::MAX]);
    check_vals!(i64, [i64::MIN, i64::MIN + 1, -9_999_999_999_999, -1, 0, 1, 10_000_000_000_000_000, i64::MAX]);
    check_vals!(u64, [0, 1, u32::MAX as u64, u32::MAX as u64 + 1, 10_000_000_000_000_000_000, u64::MAX]);
    check_vals!(i128, [i128::MIN, i128::MIN + 1, -170_141_183_460_469_231_731_687_303_715_884_105_72, -1, 0, 1, 100_000_000_000_000_000_000_000_000_000_000_000_000, i128::MAX]);
    check_vals!(u128, [0, 1, u64::MAX as u128, u64::MAX as u128 + 1, 100_000_000_000_000_000_000_000_000_000_000_000_000, u128::MAX]);
    check_vals!(isize, [isize::MIN, -42, 0, 42, isize::MAX]);
    check_vals!(usize, [0, 1, 12345, usize::MAX]);

    let mut cloned = buf.clone();
    println!("{}cloned={}", out, cloned.format(-987654321i64));
}
"""

DRIVER_RYU = r"""
fn fmt_f64(buf: &mut ryu::Buffer, v: f64) -> String {
    let s1 = buf.format(v).to_string();
    if v.is_finite() {
        let s2 = buf.format_finite(v).to_string();
        assert_eq!(s1, s2);
        let mut raw_buf = [0u8; 32];
        let n = unsafe { ryu::raw::format64(v, raw_buf.as_mut_ptr()) };
        let s3 = core::str::from_utf8(&raw_buf[..n]).unwrap();
        assert_eq!(s1, s3);
    }
    s1
}

fn fmt_f32(buf: &mut ryu::Buffer, v: f32) -> String {
    let s1 = buf.format(v).to_string();
    if v.is_finite() {
        let s2 = buf.format_finite(v).to_string();
        assert_eq!(s1, s2);
        let mut raw_buf = [0u8; 24];
        let n = unsafe { ryu::raw::format32(v, raw_buf.as_mut_ptr()) };
        let s3 = core::str::from_utf8(&raw_buf[..n]).unwrap();
        assert_eq!(s1, s3);
    }
    s1
}

fn main() {
    let mut buf = ryu::Buffer::new();
    let f64_cases: [f64; 20] = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        0.2,
        0.3,
        1.2345678901234567,
        -9876543210.987654,
        1e-10,
        1e20,
        1e-308,
        f64::MIN_POSITIVE,
        f64::from_bits(1),
        f64::from_bits(0x8000_0000_0000_0001),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];
    for (i, &v) in f64_cases.iter().enumerate() {
        println!("f64[{}]={}", i, fmt_f64(&mut buf, v));
    }

    let f32_cases: [f32; 16] = [
        0.0,
        -0.0,
        1.0,
        -1.0,
        0.1,
        3.1415927,
        1e-7,
        1e15,
        f32::MIN_POSITIVE,
        f32::from_bits(1),
        f32::from_bits(0x8000_0001),
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
    ];
    for (i, &v) in f32_cases.iter().enumerate() {
        println!("f32[{}]={}", i, fmt_f32(&mut buf, v));
    }
}
"""

DRIVER_ADLER2 = r"""
use adler2::{adler32, adler32_slice, Adler32};
use std::io::Cursor;

fn main() {
    let empty: &[u8] = b"";
    println!("empty={:#010x}", adler32_slice(empty));
    println!("wikipedia={:#010x}", adler32_slice(b"Wikipedia"));

    for len in [0usize, 1, 2, 15, 16, 63, 64, 5551, 5552, 5553, 11104, 16384] {
        let mut data = Vec::with_capacity(len);
        for i in 0..len {
            data.push(((i.wrapping_mul(131).wrapping_add(17)) & 0xFF) as u8);
        }
        let whole = adler32_slice(&data);

        let mut inc = Adler32::new();
        for chunk in data.chunks(137) {
            inc.write_slice(chunk);
        }
        assert_eq!(whole, inc.checksum());

        let reader_sum = adler32(Cursor::new(&data)).unwrap();
        assert_eq!(whole, reader_sum);

        let mut sat = vec![0xFFu8; len];
        let sat_sum = adler32_slice(&sat);
        if len >= 10 {
            let split = len / 2;
            let first = adler32_slice(&sat[..split]);
            let mut resumed = Adler32::from_checksum(first);
            resumed.write_slice(&sat[split..]);
            assert_eq!(sat_sum, resumed.checksum());
        }
        sat.clear();
        println!("len={}:mix={:#010x},sat={:#010x}", len, whole, sat_sum);
    }
}
"""

DRIVER_HEX = r"""
use hex::{decode, decode_in_slice, decode_to_slice, encode, encode_to_slice, encode_to_slice_upper, encode_upper, FromHex, FromHexError, ToHex};

fn main() {
    let raw: [u8; 8] = [0x00, 0x01, 0x0F, 0x10, 0x7F, 0x80, 0xFE, 0xFF];
    let lo = encode(&raw);
    let hi = encode_upper(&raw);
    let lo_trait: String = raw.encode_hex();
    let hi_trait: String = raw.encode_hex_upper();
    assert_eq!(lo, lo_trait);
    assert_eq!(hi, hi_trait);

    let dec1 = decode(&lo).unwrap();
    let dec2 = decode(&hi).unwrap();
    assert_eq!(dec1, raw);
    assert_eq!(dec2, raw);

    let arr4 = <[u8; 4]>::from_hex("deadBEEF").unwrap();
    let vec_dec = Vec::<u8>::from_hex("0123456789abcdefABCDEF").unwrap();

    let mut slice_out = [0u8; 8];
    decode_to_slice(&lo, &mut slice_out).unwrap();
    assert_eq!(slice_out, raw);

    let mut enc_buf = [0u8; 16];
    encode_to_slice(&raw, &mut enc_buf).unwrap();
    let mut enc_up_buf = [0u8; 16];
    encode_to_slice_upper(&raw, &mut enc_up_buf).unwrap();

    let mut inplace = *b"cafeBABE";
    decode_in_slice(&mut inplace).unwrap();

    let errs = [
        decode("0"),
        decode("0g"),
        decode("zz"),
        decode_to_slice("aabb", &mut [0u8; 3]).map(|_| vec![]),
        <[u8; 4]>::from_hex("aabb").map(|a| a.to_vec()),
    ];
    let err_strs: Vec<String> = errs
        .iter()
        .map(|r| match r {
            Err(e) => format!("{:?}:{}", e, e),
            Ok(_) => "ok".to_string(),
        })
        .collect();
    assert_eq!(decode("a"), Err(FromHexError::OddLength));

    println!("hex:lo={},hi={},arr4={:?},vec={:?},enc={},enc_up={},inplace={:?}",
        lo, hi, arr4, vec_dec,
        core::str::from_utf8(&enc_buf).unwrap(),
        core::str::from_utf8(&enc_up_buf).unwrap(),
        &inplace[..4]);
    println!("hex:errs={:?}", err_strs);
}
"""

DRIVER_BYTEORDER = r"""
use byteorder::{BigEndian, ByteOrder, LittleEndian, NativeEndian, NetworkEndian, ReadBytesExt, WriteBytesExt, BE, LE};
use std::io::Cursor;

fn main() {
    let mut buf = [0u8; 16];

    BE::write_u16(&mut buf[..2], 0x1234);
    let be_u16 = BigEndian::read_u16(&buf[..2]);
    LE::write_i16(&mut buf[..2], -12345);
    let le_i16 = LittleEndian::read_i16(&buf[..2]);

    BE::write_u24(&mut buf[..3], 0xAB_CDEF);
    let be_u24 = BE::read_u24(&buf[..3]);
    LE::write_i24(&mut buf[..3], -0x12_3456);
    let le_i24 = LE::read_i24(&buf[..3]);

    BE::write_u32(&mut buf[..4], 0xDEAD_BEEF);
    let be_u32 = NetworkEndian::read_u32(&buf[..4]);
    LE::write_i32(&mut buf[..4], i32::MIN + 7);
    let le_i32 = LE::read_i32(&buf[..4]);

    BE::write_u48(&mut buf[..6], 0x0123_4567_89AB);
    let be_u48 = BE::read_u48(&buf[..6]);
    LE::write_i48(&mut buf[..6], -123_456_789_012);
    let le_i48 = LE::read_i48(&buf[..6]);

    BE::write_u64(&mut buf[..8], 0x0102_0304_0506_0708);
    let be_u64 = BE::read_u64(&buf[..8]);
    LE::write_i64(&mut buf[..8], i64::MIN);
    let le_i64 = LE::read_i64(&buf[..8]);

    BE::write_u128(&mut buf[..16], 0x0123_4567_89AB_CDEF_FEDC_BA98_7654_3210);
    let be_u128 = BE::read_u128(&buf[..16]);
    LE::write_i128(&mut buf[..16], i128::MIN + 99);
    let le_i128 = LE::read_i128(&buf[..16]);

    BE::write_f32(&mut buf[..4], -123.5);
    let be_f32 = BE::read_f32(&buf[..4]);
    LE::write_f64(&mut buf[..8], 3.141592653589793);
    let le_f64 = LE::read_f64(&buf[..8]);

    NativeEndian::write_uint(&mut buf[..5], 0x11_2233_4455, 5);
    let ne_u5 = NativeEndian::read_uint(&buf[..5], 5);
    BE::write_int(&mut buf[..3], -0x10_2030, 3);
    let be_i3 = BE::read_int(&buf[..3], 3);
    LE::write_int128(&mut buf[..11], -0x01_0203_0405_0607_0809_0A0B, 11);
    let le_i11 = LE::read_int128(&buf[..11], 11);

    let mut cur = Cursor::new(Vec::new());
    cur.write_u8(0x7F).unwrap();
    cur.write_i8(-42).unwrap();
    cur.write_u16::<BE>(0xCAFE).unwrap();
    cur.write_i32::<LE>(-987654321).unwrap();
    cur.write_u64::<BE>(0x1122_3344_5566_7788).unwrap();
    cur.write_u128::<LE>(0xAAAA_BBBB_CCCC_DDDD_1111_2222_3333_4444).unwrap();
    cur.write_f64::<BE>(-0.25).unwrap();
    let bytes = cur.into_inner();

    let mut rdr = Cursor::new(&bytes);
    let r_u8 = rdr.read_u8().unwrap();
    let r_i8 = rdr.read_i8().unwrap();
    let r_u16 = rdr.read_u16::<BE>().unwrap();
    let r_i32 = rdr.read_i32::<LE>().unwrap();
    let r_u64 = rdr.read_u64::<BE>().unwrap();
    let r_u128 = rdr.read_u128::<LE>().unwrap();
    let r_f64 = rdr.read_f64::<BE>().unwrap();

    println!("bo:16=({:#x},{}),24=({:#x},{}),32=({:#x},{}),48=({:#x},{}),64=({:#x},{}),128=({:#x},{})",
        be_u16, le_i16, be_u24, le_i24, be_u32, le_i32, be_u48, le_i48, be_u64, le_i64, be_u128, le_i128);
    println!("bo:fp=({},{}),var=({:#x},{},{})", be_f32, le_f64, ne_u5, be_i3, le_i11);
    println!("bo:io=({},{},{:#x},{},{:#x},{:#x},{})", r_u8, r_i8, r_u16, r_i32, r_u64, r_u128, r_f64);
}
"""

DRIVER_BITFLAGS = r"""
use bitflags::{bitflags, Flags};
use bitflags::parser::{from_str, from_str_strict, from_str_truncate, to_writer};

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub struct Perms: u32 {
        const READ    = 0b0000_0001;
        const WRITE   = 0b0000_0010;
        const EXEC    = 0b0000_0100;
        const RW      = Self::READ.bits() | Self::WRITE.bits();
        const ALL_RWX = Self::READ.bits() | Self::WRITE.bits() | Self::EXEC.bits();
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct BigFlags: u128 {
        const LOW  = 1 << 0;
        const MID  = 1 << 64;
        const HIGH = 1 << 127;
    }
}

fn main() {
    let mut f = Perms::READ | Perms::EXEC;
    assert!(f.contains(Perms::READ));
    assert!(f.intersects(Perms::RW));
    assert!(!f.contains(Perms::RW));

    f.insert(Perms::WRITE);
    assert_eq!(f, Perms::ALL_RWX);
    assert!(f.is_all());

    f.toggle(Perms::WRITE);
    assert_eq!(f, Perms::READ | Perms::EXEC);
    f.remove(Perms::READ);
    assert_eq!(f, Perms::EXEC);
    f.set(Perms::WRITE, true);
    assert_eq!(f, Perms::WRITE | Perms::EXEC);

    let u = Perms::READ.union(Perms::WRITE);
    let i = u.intersection(Perms::WRITE | Perms::EXEC);
    let d = u.difference(Perms::WRITE);
    let s = u.symmetric_difference(Perms::WRITE | Perms::EXEC);
    let c = Perms::READ.complement();

    let fb = Perms::from_bits(0b1111);
    let fbt = Perms::from_bits_truncate(0b1111);
    let fbr = Perms::from_bits_retain(0b1001);

    let names: Vec<(&str, u32)> = Perms::ALL_RWX.iter_names().map(|(n, v)| (n, v.bits())).collect();
    let collected: Perms = [Perms::READ, Perms::EXEC].into_iter().collect();

    let mut fmt_buf = String::new();
    to_writer(&collected, &mut fmt_buf).unwrap();
    let parsed: Perms = from_str(&fmt_buf).unwrap();
    let parsed_trunc: Perms = from_str_truncate("READ | 0x80").unwrap();
    let parsed_strict_err = from_str_strict::<Perms>("READ | 0x80").is_err();

    let bf = BigFlags::LOW | BigFlags::HIGH;
    let bf_bits: Vec<(String, u128)> = bf.iter_names().map(|(n, v)| (n.to_string(), v.bits())).collect();

    println!("bf:u={:#x},i={:#x},d={:#x},s={:#x},c={:#x}", u.bits(), i.bits(), d.bits(), s.bits(), c.bits());
    println!("bf:fb={:?},fbt={:#x},fbr={:#x},names={:?}", fb.map(|x| x.bits()), fbt.bits(), fbr.bits(), names);
    println!("bf:str={},parsed={:#x},trunc={:#x},strict_err={}", fmt_buf, parsed.bits(), parsed_trunc.bits(), parsed_strict_err);
    println!("bf:fmt=({:?}|{:b}|{:x}|{:X}|{:o})", collected, collected, collected, collected, collected);
    println!("bf:128={:#x},{:?}", bf.bits(), bf_bits);
}
"""

DRIVER_CRC32FAST = r"""
use crc32fast::{hash, Hasher};

fn main() {
    assert_eq!(hash(b""), 0x0000_0000);
    assert_eq!(hash(b"123456789"), 0xCBF4_3926);
    assert_eq!(hash(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);

    let mut data = Vec::with_capacity(4300);
    let mut s: u64 = 0x1234_5678_9ABC_DEF0;
    for _ in 0..4300 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
        data.push((s >> 32) as u8);
    }

    let mut out_hashes = Vec::new();
    for align in [0usize, 1, 3, 7, 15, 31] {
        for len in [0usize, 1, 7, 8, 15, 16, 17, 63, 64, 65, 255, 1024, 4096] {
            let slice = &data[align..align + len];
            let single = hash(slice);
            let mut h1 = Hasher::new();
            let mid = len / 3;
            h1.update(&slice[..mid]);
            h1.update(&slice[mid..]);
            assert_eq!(single, h1.clone().finalize());
            assert_eq!(h1.total_len(), len as u64);

            let mut ha = Hasher::new();
            ha.update(&slice[..mid]);
            let mut hb = Hasher::new();
            hb.update(&slice[mid..]);
            ha.combine(&hb);
            assert_eq!(single, ha.finalize());
            out_hashes.push(single);
        }
    }

    let mut h_init = Hasher::new_with_initial(0xDEAD_BEEF);
    h_init.update(b"hello");
    let v_init = h_init.clone().finalize();
    h_init.reset();
    h_init.update(b"123456789");
    assert_eq!(h_init.finalize(), 0xCBF4_3926);

    let h_len = Hasher::new_with_initial_len(0x1234_5678, 100);
    println!("crc:canon=({:#010x},{:#010x}),init={:#010x},tlen={},count={},sum={:#018x}",
        hash(b"123456789"),
        hash(b"The quick brown fox jumps over the lazy dog"),
        v_init,
        h_len.total_len(),
        out_hashes.len(),
        out_hashes.iter().fold(0u64, |acc, &x| acc.wrapping_add(x as u64)));
}
"""

DRIVER_BASE64 = r"""
#![allow(deprecated)]
use base64::{
    alphabet,
    decode, decode_engine, decode_engine_slice, decode_engine_vec,
    display::Base64Display,
    encode, encode_engine, encode_engine_slice, encode_engine_string,
    encoded_len, decoded_len_estimate,
    engine::general_purpose::{GeneralPurpose, NO_PAD, PAD, STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    read::DecoderReader,
    write::EncoderWriter,
    DecodeError, Engine,
};
use std::io::{Cursor, Read, Write};

fn main() {
    let inputs: [&[u8]; 7] = [
        b"",
        b"f",
        b"fo",
        b"foo",
        b"foob",
        b"fooba",
        b"\x00\x01\x02\x7f\x80\xfe\xffhello base64 world!",
    ];

    for (idx, &inp) in inputs.iter().enumerate() {
        let s_std = STANDARD.encode(inp);
        let s_nopad = STANDARD_NO_PAD.encode(inp);
        let s_url = URL_SAFE.encode(inp);
        let s_url_np = URL_SAFE_NO_PAD.encode(inp);

        assert_eq!(STANDARD.decode(&s_std).unwrap(), inp);
        assert_eq!(STANDARD_NO_PAD.decode(&s_nopad).unwrap(), inp);
        assert_eq!(URL_SAFE.decode(&s_url).unwrap(), inp);
        assert_eq!(URL_SAFE_NO_PAD.decode(&s_url_np).unwrap(), inp);

        let disp = format!("{}", Base64Display::new(inp, &STANDARD));
        assert_eq!(disp, s_std);

        assert_eq!(encode(inp), s_std);
        assert_eq!(decode(&s_std).unwrap(), inp);

        let mut enc_writer_buf = Vec::new();
        {
            let mut ew = EncoderWriter::new(&mut enc_writer_buf, &STANDARD);
            ew.write_all(inp).unwrap();
            ew.finish().unwrap();
        }
        assert_eq!(String::from_utf8(enc_writer_buf).unwrap(), s_std);

        let mut dec_reader = DecoderReader::new(Cursor::new(s_std.as_bytes()), &STANDARD);
        let mut round = Vec::new();
        dec_reader.read_to_end(&mut round).unwrap();
        assert_eq!(round, inp);

        println!("b64[{}]:std={},np={},url={},est=({:?},{})",
            idx, s_std, s_nopad, s_url_np, encoded_len(inp.len(), true), decoded_len_estimate(s_std.len()));
    }

    let custom = GeneralPurpose::new(&alphabet::CRYPT, NO_PAD);
    let c_enc = custom.encode(b"\xde\xad\xbe\xef\xca\xfe");
    let c_dec = custom.decode(&c_enc).unwrap();
    assert_eq!(c_dec, b"\xde\xad\xbe\xef\xca\xfe");

    let mut str_buf = String::from("prefix:");
    encode_engine_string(b"Rust!", &mut str_buf, &STANDARD);
    let mut vec_buf = vec![0xAAu8];
    decode_engine_vec("UnVzdCE=", &mut vec_buf, &STANDARD).unwrap();

    let mut slice_out = [0u8; 8];
    let n_enc = encode_engine_slice(b"abc", &mut slice_out, &STANDARD).unwrap();
    let mut dec_out = [0u8; 8];
    let n_dec = decode_engine_slice(&slice_out[..n_enc], &mut dec_out, &STANDARD).unwrap();
    assert_eq!(&dec_out[..n_dec], b"abc");
    assert_eq!(encode_engine(b"hi", &STANDARD), "aGk=");
    assert_eq!(decode_engine("aGk=", &STANDARD).unwrap(), b"hi");

    let e1 = STANDARD.decode("A");
    let e2 = STANDARD.decode("AA=");
    let e3 = STANDARD.decode("AA@A");
    let e4 = STANDARD.decode("AB==");
    assert!(matches!(e1, Err(DecodeError::InvalidLength(1))));
    assert!(matches!(e2, Err(DecodeError::InvalidPadding)));
    assert!(matches!(e3, Err(DecodeError::InvalidByte(2, b'@'))));
    assert!(matches!(e4, Err(DecodeError::InvalidLastSymbol { offset: 1, symbol: b'B', .. })));

    let pad_eng = GeneralPurpose::new(&alphabet::STANDARD, PAD);
    println!("b64:custom={},str={},vec={:?},pad_ok={},errs=({:?},{:?},{:?},{:?})",
        c_enc, str_buf, vec_buf, pad_eng.encode(b"z"), e1, e2, e3, e4);
}
"""

DRIVER_MEMCHR = r"""
use memchr::{
    memchr, memchr2, memchr2_iter, memchr3, memchr3_iter, memchr_iter,
    memmem, memrchr, memrchr2, memrchr3, memrchr_iter,
};

fn main() {
    let hay = b"abc\x00def\x80\xffabc\x00xyz_ababa_end";

    let c1 = memchr(b'\x00', hay);
    let r1 = memrchr(b'\x00', hay);
    let c2 = memchr2(b'\x80', b'z', hay);
    let r2 = memrchr2(b'\x80', b'a', hay);
    let c3 = memchr3(b'x', b'y', b'z', hay);
    let r3 = memrchr3(b'x', b'y', b'z', hay);

    let it1: Vec<usize> = memchr_iter(b'a', hay).collect();
    let rit1: Vec<usize> = memrchr_iter(b'a', hay).collect();
    let rev_it1: Vec<usize> = memchr_iter(b'a', hay).rev().collect();
    assert_eq!(rit1, rev_it1);

    let it2: Vec<usize> = memchr2_iter(b'\x00', b'_', hay).collect();
    let it3: Vec<usize> = memchr3_iter(b'a', b'b', b'c', b"abccba").collect();

    let mm1 = memmem::find(hay, b"ababa");
    let mmr = memmem::rfind(hay, b"abc");
    let mmi: Vec<usize> = memmem::find_iter(b"aaaaa", b"aa").collect();
    let mmri: Vec<usize> = memmem::rfind_iter(b"ababa", b"aba").collect();

    let mut big = vec![b'.'; 300];
    big[0] = b'S';
    big[137..147].copy_from_slice(b"needle_123");
    big[280..290].copy_from_slice(b"needle_123");
    let finder = memmem::Finder::new(b"needle_123").into_owned();
    let big_hits: Vec<usize> = finder.find_iter(&big).collect();
    let rfinder = memmem::FinderBuilder::new().build_reverse(b"needle_123");
    let big_rhits: Vec<usize> = rfinder.rfind_iter(&big).collect();

    assert_eq!(memchr(b'a', b""), None);
    assert_eq!(memmem::find(b"abc", b""), Some(0));

    println!("mc:c=({:?},{:?},{:?},{:?},{:?},{:?})", c1, r1, c2, r2, c3, r3);
    println!("mc:it=({:?},{:?},{:?})", it1, it2, it3);
    println!("mc:mm=({:?},{:?},{:?},{:?},{:?},{:?})", mm1, mmr, mmi, mmri, big_hits, big_rhits);
}
"""

DRIVER_ONCE_CELL = r"""
use once_cell::race::{OnceBool, OnceBox, OnceNonZeroUsize, OnceRef};
use once_cell::sync::{Lazy as SyncLazy, OnceCell as SyncOnceCell};
use once_cell::unsync::{Lazy as UnsyncLazy, OnceCell as UnsyncOnceCell};
use std::num::NonZeroUsize;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Barrier;

struct DropCounter<'a>(&'a AtomicUsize, i32);
impl Drop for DropCounter<'_> {
    fn drop(&mut self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

static GLOBAL_LAZY: SyncLazy<Vec<i32>> = SyncLazy::new(|| vec![10, 20, 30]);
static GLOBAL_CELL: SyncOnceCell<String> = SyncOnceCell::new();
static GLOBAL_REF: OnceRef<'static, i32> = OnceRef::new();
static STATIC_NUM: i32 = 777;

fn main() {
    // 1. unsync::OnceCell & Lazy
    let uc = UnsyncOnceCell::<String>::new();
    assert!(uc.get().is_none());
    let v = uc.get_or_init(|| String::from("hello"));
    assert_eq!(v, "hello");
    assert_eq!(uc.set(String::from("dup")).unwrap_err(), "dup");

    let mut uc2 = UnsyncOnceCell::with_value(100i32);
    *uc2.get_mut().unwrap() += 23;
    assert_eq!(uc2.take(), Some(123));
    assert_eq!(uc2.into_inner(), None);

    let ul = UnsyncLazy::new(|| String::from("lazy_unsync"));
    assert!(UnsyncLazy::get(&ul).is_none());
    assert_eq!(&*ul, "lazy_unsync");
    let val = UnsyncLazy::into_value(ul).ok().unwrap();

    // 2. sync::OnceCell & Lazy + poison recovery + multi-thread wait
    let sc = SyncOnceCell::<i32>::new();
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        let _ = sc.get_or_init(|| -> i32 { panic!("init panic") });
    }));
    std::panic::set_hook(prev_hook);
    assert!(panicked.is_err());
    assert_eq!(*sc.get_or_init(|| 55), 55);

    let barrier = Barrier::new(4);
    let shared = SyncOnceCell::<u64>::new();
    let init_calls = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for tid in 0..4usize {
            let b = &barrier;
            let cell = &shared;
            let cnt = &init_calls;
            s.spawn(move || {
                b.wait();
                let r = if tid == 3 {
                    cell.wait()
                } else {
                    cell.get_or_init(|| {
                        cnt.fetch_add(1, Ordering::SeqCst);
                        0xABCD
                    })
                };
                assert_eq!(*r, 0xABCD);
            });
        }
    });
    assert_eq!(init_calls.load(Ordering::SeqCst), 1);

    let g_res = GLOBAL_CELL.get_or_init(|| format!("sum={}", GLOBAL_LAZY.iter().sum::<i32>()));

    // 3. race primitives + Drop accounting
    let ob = OnceBool::new();
    let ob_v = ob.get_or_init(|| true);
    let onz = OnceNonZeroUsize::new();
    let onz_v = onz.get_or_init(|| NonZeroUsize::new(9).unwrap());
    let oref_v = GLOBAL_REF.get_or_init(|| &STATIC_NUM);

    let drops = AtomicUsize::new(0);
    {
        let obox = OnceBox::new();
        let r1 = obox.get_or_init(|| Box::new(DropCounter(&drops, 1)));
        let r2 = obox.set(Box::new(DropCounter(&drops, 2)));
        assert!(r2.is_err());
        drop(r2);
        assert_eq!(r1.1, 1);
        assert_eq!(drops.load(Ordering::SeqCst), 1); // rejected box dropped
    }
    assert_eq!(drops.load(Ordering::SeqCst), 2); // stored box dropped

    println!("oc:unsync={},g={},sync=({},{:?}),race=({},{},{},drops={})",
        val, g_res, *shared.get().unwrap(), *GLOBAL_LAZY, ob_v, onz_v.get(), *oref_v, drops.load(Ordering::SeqCst));
}
"""

DRIVER_SMALLVEC = r"""
#![allow(deprecated)]
use smallvec::{smallvec, smallvec_inline, SmallVec};
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

static LIVE: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
struct Tracked(i32);
impl Tracked {
    fn new(v: i32) -> Self {
        LIVE.fetch_add(1, Ordering::SeqCst);
        Tracked(v)
    }
}
impl Drop for Tracked {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

fn main() {
    {
        let mut sv: SmallVec<[i32; 4]> = smallvec![10, 20, 30];
        assert!(!sv.spilled());
        sv.push(40);
        assert!(!sv.spilled());
        sv.push(50);
        assert!(sv.spilled());

        sv.insert(2, 25);
        assert_eq!(sv.remove(1), 20);
        assert_eq!(sv.swap_remove(0), 10);
        sv.retain(|x| *x >= 25);
        sv.dedup();
        sv.resize(5, 99);
        let drained: Vec<i32> = sv.drain(1..3).collect();
        sv.shrink_to_fit();
        println!("sv:i32={:?},drained={:?},cap={}", sv.as_slice(), drained, sv.capacity());
    }

    {
        let mut tv: SmallVec<[Tracked; 2]> = SmallVec::new();
        tv.push(Tracked::new(1));
        tv.push(Tracked::new(2));
        assert!(!tv.spilled());
        tv.push(Tracked::new(3));
        assert!(tv.spilled());
        assert_eq!(LIVE.load(Ordering::SeqCst), 3);
        let popped = tv.pop().unwrap();
        assert_eq!(popped.0, 3);
        drop(popped);
        assert_eq!(LIVE.load(Ordering::SeqCst), 2);
        tv.truncate(1);
        assert_eq!(LIVE.load(Ordering::SeqCst), 1);
    }
    assert_eq!(LIVE.load(Ordering::SeqCst), 0);

    let inl = smallvec_inline![7i32; 3];
    let into_arr = inl.into_inner().unwrap();

    let mut wv: SmallVec<[u8; 4]> = SmallVec::new();
    wv.write_all(b"hello_smallvec").unwrap();
    let as_vec = wv.into_vec();

    let mut zst: SmallVec<[(); 4]> = SmallVec::new();
    for _ in 0..10 { zst.push(()); }

    let mut zero_inl: SmallVec<[i32; 0]> = SmallVec::from_slice(&[3, 1, 4]);
    zero_inl.extend([1, 5]);

    println!("sv:inl={:?},wv={},zst_len={},zero={:?},live={}",
        into_arr, String::from_utf8(as_vec).unwrap(), zst.len(), zero_inl.as_slice(), LIVE.load(Ordering::SeqCst));
}
"""

DRIVER_REGEX_LITE = r"""
use regex_lite::{escape, Regex, RegexBuilder};

fn main() {
    let re = Regex::new(r"(?m)^([a-z_]+):([0-9]+)=(.+)$").unwrap();
    let hay = "alpha:12=foo\nbeta_two:999=bar baz\ngamma:0=end\n";
    assert!(re.is_match(hay));

    let mut caps_out = Vec::new();
    for (_, [k, n, v]) in re.captures_iter(hay).map(|c| c.extract()) {
        caps_out.push(format!("{}|{}|{}", k, n, v));
    }

    let ci = RegexBuilder::new(r"hello\s+(world|rust)")
        .case_insensitive(true)
        .build()
        .unwrap();
    let m = ci.find("say HELLO   Rust!").unwrap();
    let replaced = ci.replace_all("hello world and HELLO rust", "[$1]");

    let parts: Vec<&str> = Regex::new(r"[,;\s]+").unwrap().split("a, b;c   d").collect();
    let esc = escape("a+b*(c)?[0]");
    let err_cases = [
        Regex::new("[").is_err(),
        Regex::new("(unclosed").is_err(),
        Regex::new("*bad").is_err(),
        Regex::new("a{5,2}").is_err(),
    ];

    println!("re:caps={:?}", caps_out);
    println!("re:m=({},{},{}),rep={},parts={:?},esc={},errs={:?}",
        m.start(), m.end(), m.as_str(), replaced, parts, esc, err_cases);
}
"""

DRIVER_FASTRAND = r"""
use fastrand::Rng;

fn main() {
    let mut r = Rng::with_seed(0x0123_4567_89AB_CDEF);
    let a = r.u64(..);
    let b = r.i32(-100..=100);
    let c = r.u128(10..1_000_000_000_000_000_000);
    let d = r.i128(-500..=500);
    let e = r.bool();
    let f = r.f64();
    let g = r.f32_inclusive();
    let ch1 = r.alphanumeric();
    let ch2 = r.char('a'..='z');
    let ch3 = r.digit(16);

    let mut arr = [1, 2, 3, 4, 5, 6, 7, 8];
    r.shuffle(&mut arr);
    let chosen = r.choice(&arr).copied();
    let multi = r.choose_multiple(0..20i32, 5);

    let mut bytes = [0u8; 8];
    r.fill(&mut bytes);

    let mut forked = r.fork();
    let f1 = forked.u64(..);
    let r1 = r.u64(..);

    fastrand::seed(42);
    let g1 = fastrand::u32(0..1000);
    fastrand::seed(42);
    let g2 = fastrand::u32(0..1000);
    assert_eq!(g1, g2);

    println!("fr:vals=({},{},{},{},{},{:.12},{:.6},{},{},{})",
        a, b, c, d, e, f, g, ch1, ch2, ch3);
    println!("fr:arr={:?},chosen={:?},multi={:?},bytes={:?},fork=({},{}),g={}",
        arr, chosen, multi, bytes, f1, r1, g1);
}
"""

DRIVER_UNICODE_WIDTH = r"""
use unicode_width::{char_iter_width, char_iter_width_cjk, UnicodeWidthChar, UnicodeWidthStr, UNICODE_VERSION};

fn main() {
    let chars = ['\0', '\n', 'a', '\u{00AD}', '\u{0301}', '\u{00A1}', '\u{2081}', 'ｈ', '漢', '👩', '🔬', '\u{1100}', '\u{1160}'];
    let cw: Vec<(Option<usize>, Option<usize>)> = chars
        .iter()
        .map(|&c| (c.width(), c.width_cjk()))
        .collect();

    let strs = [
        "",
        "hello",
        "e\u{0301}",
        "ｈｅｌｌｏ",
        "\u{2081}\u{2082}\u{2083}",
        "👩\u{200D}🔬",
        "कषक्ष",
        "ﾊﾟｸﾞ",
        "漢字ABC",
    ];
    let sw: Vec<(usize, usize, usize, usize)> = strs
        .iter()
        .map(|s| (s.width(), s.width_cjk(), char_iter_width(s.chars()), char_iter_width_cjk(s.chars())))
        .collect();

    println!("uw:ver={:?},cw={:?}", UNICODE_VERSION, cw);
    println!("uw:sw={:?}", sw);
}
"""

DRIVER_SEMVER = r"""
use semver::{BuildMetadata, Comparator, Op, Prerelease, Version, VersionReq};

fn main() {
    let mut vs: Vec<Version> = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0+20130313144700",
        "1.0.0",
        "2.1.0+exp.sha.5114f85",
    ]
    .iter()
    .map(|s| Version::parse(s).unwrap())
    .collect();
    vs.sort();

    let v1 = Version::parse("1.2.3-alpha.1+build.5").unwrap();
    let v2 = Version::parse("1.2.3-alpha.1+build.99").unwrap();
    assert_eq!(v1.cmp_precedence(&v2), core::cmp::Ordering::Equal);
    assert_ne!(v1, v2);

    let reqs = [
        "^1.2.3",
        "~1.2.3",
        ">=1.2.0, <2.0.0",
        "=1.2.3-alpha.1",
        "*",
    ];
    let test_vs = ["1.2.2", "1.2.3", "1.2.3-alpha.1", "1.9.0", "2.0.0"];
    let mut matrix = Vec::new();
    for r_str in reqs {
        let req = VersionReq::parse(r_str).unwrap();
        let row: Vec<bool> = test_vs
            .iter()
            .map(|v_str| req.matches(&Version::parse(v_str).unwrap()))
            .collect();
        matrix.push((r_str, row));
    }

    let comp = Comparator::parse(">=1.2.3-beta.1").unwrap();
    let pre = Prerelease::new("rc.2").unwrap();
    let bld = BuildMetadata::new("sha.abc").unwrap();
    let errs = [
        Version::parse("").is_err(),
        Version::parse("1.2").is_err(),
        Version::parse("01.2.3").is_err(),
        Version::parse("1.2.3-01").is_err(),
    ];

    println!("sv:sorted={:?}", vs.iter().map(|v| v.to_string()).collect::<Vec<_>>());
    println!("sv:matrix={:?},op={:?},pre={},bld={},errs={:?}",
        matrix, comp.op == Op::GreaterEq, pre.as_str(), bld.as_str(), errs);
}
"""

DRIVER_HMAC_SHA256 = r"""
use hmac_sha256::{Hash, HKDF, HMAC};

fn to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        s.push_str(&format!("{:02x}", b));
    }
    s
}

fn main() {
    let h_empty = Hash::hash(b"");
    let h_abc = Hash::hash(b"abc");
    let mut st = Hash::new();
    st.update(b"abcdbcdecdefdefgefghfghighij");
    st.update(b"hijkijkljklmklmnlmnomnopnopq");
    let h_long = st.finalize();

    let mut million_like = Hash::new();
    let chunk = [b'a'; 100];
    for _ in 0..10 {
        million_like.update(&chunk);
    }
    let h_1k = million_like.finalize();
    assert!(Hash::verify(b"abc", &h_abc));
    assert!(!Hash::verify(b"abd", &h_abc));

    let mac1 = HMAC::mac(b"Hi There", [0x0bu8; 20]);
    let mut hmac_st = HMAC::new(b"Jefe");
    hmac_st.update(b"what do ya want ");
    hmac_st.update(b"for nothing?");
    let mac2 = hmac_st.finalize();
    assert!(HMAC::verify(b"Hi There", [0x0bu8; 20], &mac1));

    let prk = HKDF::extract(b"salt", b"ikm-secret");
    let mut okm = [0u8; 42];
    HKDF::expand(&mut okm, &prk, b"info-context");

    println!("sha:empty={}", to_hex(&h_empty));
    println!("sha:abc={}", to_hex(&h_abc));
    println!("sha:long={}", to_hex(&h_long));
    println!("sha:1k={}", to_hex(&h_1k));
    println!("hmac:1={},2={}", to_hex(&mac1), to_hex(&mac2));
    println!("hkdf:prk={},okm={}", to_hex(&prk), to_hex(&okm));
}
"""


# ==============================================================================
# Pinned Crates Inventory
# ==============================================================================

CRATES: Tuple[CrateSpec, ...] = (
    # ---- Tier 1 ----
    CrateSpec(
        name="cfg-if",
        tier="tier1",
        repo_url="https://github.com/rust-lang/cfg-if.git",
        pinned_commit="14432a28e180ec717933714aed7828fc7ed2fd29",
        pinned_note="v1.0.5 (master)",
        crate_name="cfg_if",
        crate_dir="cfg-if",
        lib_src="src/lib.rs",
        edition="2018",
        features=(),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/xcrate.rs", label="tests/xcrate.rs"),
        ),
        driver_code=DRIVER_CFG_IF,
    ),
    CrateSpec(
        name="fnv",
        tier="tier1",
        repo_url="https://github.com/servo/rust-fnv.git",
        pinned_commit="4e55052a343a4372c191141f29a17ab829cf1dbc",
        pinned_note="v1.0.7 (main)",
        crate_name="fnv",
        crate_dir="fnv",
        lib_src="lib.rs",
        edition="2021",
        features=("std",),
        upstream_tests=(
            UpstreamTestSpec("lib.rs", is_lib_tests=True, label="lib"),
        ),
        driver_code=DRIVER_FNV,
    ),
    CrateSpec(
        name="itoa",
        tier="tier1",
        repo_url="https://github.com/dtolnay/itoa",
        pinned_commit="9339ca99a43c550b5ee36e2afe524d1c90413461",
        pinned_note="v1.0.19",
        crate_name="itoa",
        crate_dir="itoa",
        lib_src="src/lib.rs",
        edition="2021",
        features=(),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/test.rs", label="tests/test.rs"),
        ),
        driver_code=DRIVER_ITOA,
    ),
    CrateSpec(
        name="ryu",
        tier="tier1",
        repo_url="https://github.com/dtolnay/ryu.git",
        pinned_commit="75f9e707e77c89717ffb9c2a01fe2c28a016cc82",
        pinned_note="v1.0.23",
        crate_name="ryu",
        crate_dir="ryu",
        lib_src="src/lib.rs",
        edition="2021",
        features=(),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/common_test.rs", label="tests/common_test.rs"),
            UpstreamTestSpec("tests/d2s_intrinsics_test.rs", label="tests/d2s_intrinsics_test.rs"),
            UpstreamTestSpec("tests/d2s_table_test.rs", label="tests/d2s_table_test.rs"),
            UpstreamTestSpec("tests/s2d_test.rs", label="tests/s2d_test.rs"),
            UpstreamTestSpec("tests/s2f_test.rs", label="tests/s2f_test.rs"),
        ),
        driver_code=DRIVER_RYU,
    ),
    CrateSpec(
        name="adler2",
        tier="tier1",
        repo_url="https://github.com/oyvindln/adler2.git",
        pinned_commit="89a031a0f42eeff31c70dc598b398cbf31f1680f",
        pinned_note="v2.0.1",
        crate_name="adler2",
        crate_dir="adler2",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std",),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
        ),
        driver_code=DRIVER_ADLER2,
    ),
    CrateSpec(
        name="hex",
        tier="tier1",
        repo_url="https://github.com/KokaKiwi/rust-hex.git",
        pinned_commit="e25a8701f7f6b5ec4acedffcb4a45cfb69cc34eb",
        pinned_note="v0.4.3",
        crate_name="hex",
        crate_dir="hex",
        lib_src="src/lib.rs",
        edition="2018",
        features=("std", "alloc"),
        # NOTE: hex src/lib.rs #[cfg(test)] uses `pretty_assertions`; tests/version-number.rs uses `version_sync`.
        upstream_tests=(),
        driver_code=DRIVER_HEX,
    ),
    CrateSpec(
        name="byteorder",
        tier="tier1",
        repo_url="https://github.com/BurntSushi/byteorder.git",
        pinned_commit="26fab7072f690578170fec7dc1563d8a7b0e15a6",
        pinned_note="v1.5.1",
        crate_name="byteorder",
        crate_dir="byteorder",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std",),
        # NOTE: byteorder #[cfg(test)] uses `quickcheck` + `rand`.
        upstream_tests=(),
        driver_code=DRIVER_BYTEORDER,
    ),
    CrateSpec(
        name="bitflags",
        tier="tier1",
        repo_url="https://github.com/bitflags/bitflags.git",
        pinned_commit="8384f6f6e1fd1ab3f448ccf17d400a9e1d6a5280",
        pinned_note="v2.13.2 (default features without serde)",
        crate_name="bitflags",
        crate_dir="bitflags",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std",),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/basic.rs", label="tests/basic.rs"),
        ),
        driver_code=DRIVER_BITFLAGS,
    ),
    # ---- Tier 2 ----
    CrateSpec(
        name="crc32fast",
        tier="tier2",
        repo_url="https://github.com/srijs/rust-crc32fast.git",
        pinned_commit="cde6bff6692e2e3fbfb97cb62201b46a05a34bc5",
        pinned_note="v1.5.6 (pure software fallback via -C target-feature=-sse2)",
        crate_name="crc32fast",
        crate_dir="crc32fast",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std",),
        deps=("cfg-if",),
        extra_rlib_flags=("-C", "target-feature=-sse2"),
        simd_rlib_flags=(),
        upstream_tests=(
            UpstreamTestSpec("tests/exhaustive.rs", label="tests/exhaustive.rs"),
        ),
        driver_code=DRIVER_CRC32FAST,
    ),
    CrateSpec(
        name="base64",
        tier="tier2",
        repo_url="https://github.com/marshallpierce/rust-base64.git",
        pinned_commit="0695a61d83f568f4892ac3036001925a9b5c375b",
        pinned_note="v0.23.1",
        crate_name="base64",
        crate_dir="base64",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std", "alloc"),
        upstream_tests=(
            UpstreamTestSpec("tests/encode.rs", label="tests/encode.rs"),
        ),
        driver_code=DRIVER_BASE64,
    ),
    CrateSpec(
        name="memchr",
        tier="tier2",
        repo_url="https://github.com/BurntSushi/memchr.git",
        pinned_commit="9a179612d1a534ccd33546b9b21b44cc4ab3dfa6",
        pinned_note="v2.8.4 (pure-Rust fallback via -C target-feature=-sse2)",
        crate_name="memchr",
        crate_dir="memchr",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std", "alloc"),
        extra_rlib_flags=("-C", "target-feature=-sse2"),
        simd_rlib_flags=(),
        # NOTE: memchr #[cfg(test)] uses `quickcheck` + `arbitrary`.
        upstream_tests=(),
        driver_code=DRIVER_MEMCHR,
    ),
    CrateSpec(
        name="once_cell",
        tier="tier2",
        repo_url="https://github.com/matklad/once_cell.git",
        pinned_commit="80fe900b21f6d76c1a2ed74d3343e8a3a88c46d0",
        pinned_note="v1.21.4",
        crate_name="once_cell",
        crate_dir="once_cell",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std", "alloc", "race"),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/it/main.rs", needs_once_cell_example=True, label="tests/it/main.rs"),
        ),
        driver_code=DRIVER_ONCE_CELL,
    ),
    CrateSpec(
        name="smallvec",
        tier="tier2",
        repo_url="https://github.com/servo/rust-smallvec.git",
        pinned_commit="3de9b2636614215f41f9a911f4fb4e110d01e0b8",
        pinned_note="v1.16.6 (branch v1)",
        crate_name="smallvec",
        crate_dir="smallvec",
        lib_src="src/lib.rs",
        edition="2018",
        features=("const_generics", "const_new", "write"),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/macro.rs", label="tests/macro.rs"),
        ),
        driver_code=DRIVER_SMALLVEC,
    ),
    # ---- Stretch ----
    CrateSpec(
        name="regex-lite",
        tier="stretch",
        repo_url="https://github.com/rust-lang/regex.git",
        pinned_commit="fde4946d4a3cb367338a21493ec91ec7106a12b4",
        pinned_note="regex-lite v0.1.9 (rust-lang/regex)",
        crate_name="regex_lite",
        crate_dir="regex/regex-lite",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std", "string"),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
        ),
        driver_code=DRIVER_REGEX_LITE,
    ),
    CrateSpec(
        name="fastrand",
        tier="stretch",
        repo_url="https://github.com/smol-rs/fastrand.git",
        pinned_commit="3ec0158cfee9bba43dccd3132fa07f1388f6b6cd",
        pinned_note="v2.5.0",
        crate_name="fastrand",
        crate_dir="fastrand",
        lib_src="src/lib.rs",
        edition="2018",
        features=("std", "alloc"),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/char.rs", label="tests/char.rs"),
        ),
        driver_code=DRIVER_FASTRAND,
    ),
    CrateSpec(
        name="unicode-width",
        tier="stretch",
        repo_url="https://github.com/unicode-rs/unicode-width.git",
        pinned_commit="f8c8b20d0ef0102dc4c136bcd5a1b39d2aef8a69",
        pinned_note="v0.2.3",
        crate_name="unicode_width",
        crate_dir="unicode-width",
        lib_src="src/lib.rs",
        edition="2021",
        features=("cjk",),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
            UpstreamTestSpec("tests/tests.rs", cwd_crate_root=True, label="tests/tests.rs"),
        ),
        driver_code=DRIVER_UNICODE_WIDTH,
    ),
    CrateSpec(
        name="semver",
        tier="stretch",
        repo_url="https://github.com/dtolnay/semver.git",
        pinned_commit="9e60e4c214ce1d6df47e0db031eb5bf9453789d4",
        pinned_note="v1.0.28",
        crate_name="semver",
        crate_dir="semver",
        lib_src="src/lib.rs",
        edition="2021",
        features=("std",),
        upstream_tests=(
            UpstreamTestSpec("tests/test_autotrait.rs", label="tests/test_autotrait.rs"),
            UpstreamTestSpec("tests/test_identifier.rs", label="tests/test_identifier.rs"),
            UpstreamTestSpec("tests/test_version.rs", label="tests/test_version.rs"),
            UpstreamTestSpec("tests/test_version_req.rs", label="tests/test_version_req.rs"),
        ),
        driver_code=DRIVER_SEMVER,
    ),
    CrateSpec(
        name="hmac-sha256",
        tier="stretch",
        repo_url="https://github.com/jedisct1/rust-hmac-sha256.git",
        pinned_commit="d443f162f49eff83d226368b18d67d511716ce4f",
        pinned_note="v1.1.16",
        crate_name="hmac_sha256",
        crate_dir="hmac-sha256",
        lib_src="src/lib.rs",
        edition="2021",
        features=(),
        upstream_tests=(
            UpstreamTestSpec("src/lib.rs", is_lib_tests=True, label="lib"),
        ),
        driver_code=DRIVER_HMAC_SHA256,
    ),
)

CRATE_BY_NAME: Dict[str, CrateSpec] = {c.name: c for c in CRATES}


# ==============================================================================
# Negative Compile-Fail Suite (must fail with expected E0xxx in rustc & silk)
# ==============================================================================

NEGATIVE_TESTS: Tuple[Tuple[str, str, str], ...] = (
    ("E0308_type_mismatch", "E0308", 'fn main() {\n    let _x: i32 = "hello";\n}\n'),
    ("E0004_non_exhaustive_match", "E0004", 'enum E { A, B }\nfn f(e: E) -> i32 { match e { E::A => 1 } }\nfn main() { let _ = f(E::A); }\n'),
    ("E0382_use_after_move", "E0382", 'fn main() {\n    let s = String::from("hi");\n    let _t = s;\n    let _u = s;\n}\n'),
    ("E0499_double_mut_borrow", "E0499", 'fn main() {\n    let mut x = 1;\n    let a = &mut x;\n    let b = &mut x;\n    *a += 1;\n    *b += 1;\n}\n'),
    ("E0502_shared_and_mut_borrow", "E0502", 'fn main() {\n    let mut x = 1;\n    let a = &x;\n    let b = &mut x;\n    *b += 1;\n    let _ = *a;\n}\n'),
    ("E0515_return_local_ref", "E0515", "fn bad<'a>() -> &'a i32 {\n    let x = 5;\n    &x\n}\nfn main() { let _ = bad(); }\n"),
    ("E0597_borrowed_not_long_enough", "E0597", 'static Z: i32 = 0;\nfn main() {\n    let mut r: &i32 = &Z;\n    { let x = 5; r = &x; }\n    let _ = *r;\n}\n'),
    ("E0133_unsafe_required", "E0133", 'unsafe fn danger() -> i32 { 42 }\nfn main() { let _ = danger(); }\n'),
    ("E0277_missing_trait", "E0277", 'struct NoClone;\nfn need<T: Clone>(v: T) -> T { v }\nfn main() { let _ = need(NoClone); }\n'),
    ("E0603_private_item", "E0603", 'mod m {\n    pub fn ok() -> i32 { 1 }\n    fn secret() -> i32 { 2 }\n}\nfn main() { let _ = m::secret(); }\n'),
    ("E0080_const_eval_error", "E0080", 'const ARR: [i32; 1] = [1];\nconst BAD: i32 = ARR[5];\nfn main() { let _ = BAD; }\n'),
    ("E0384_assign_immutable", "E0384", 'fn main() {\n    let x = 10;\n    x = 20;\n    let _ = x;\n}\n'),
)


# ==============================================================================
# Compiler Configurations
# ==============================================================================

@dataclass(frozen=True)
class CompilerConfig:
    label: str
    kind: str  # "rustc" or "silk"
    backend: Optional[str]  # None for rustc, "direct" or "llvm" for silk
    opt_level: str  # "0" or "2"


ALL_CONFIGS: Tuple[CompilerConfig, ...] = (
    CompilerConfig("rustc-O0", "rustc", None, "0"),
    CompilerConfig("rustc-O2", "rustc", None, "2"),
    CompilerConfig("silk-direct-O0", "silk", "direct", "0"),
    CompilerConfig("silk-direct-O2", "silk", "direct", "2"),
    CompilerConfig("silk-llvm-O0", "silk", "llvm", "0"),
    CompilerConfig("silk-llvm-O2", "silk", "llvm", "2"),
)


def opt_flags(cfg: CompilerConfig) -> List[str]:
    return ["-O"] if cfg.opt_level == "2" else ["-C", "opt-level=0"]


def compiler_base_cmd(
    cfg: CompilerConfig,
    rustc_bin: Path,
    silk_bin: Path,
    cache_dir: Optional[Path] = None,
    no_cache: bool = False,
) -> List[str]:
    if cfg.kind == "rustc":
        return [str(rustc_bin)] + opt_flags(cfg)
    cmd = [str(silk_bin), "rustc", f"--backend={cfg.backend}"] + opt_flags(cfg)
    if cache_dir is not None:
        cmd += ["--cache-dir", str(cache_dir)]
    if no_cache:
        cmd += ["--no-cache"]
    return cmd


# ==============================================================================
# Helpers
# ==============================================================================

def run_cmd(
    cmd: Sequence[str],
    cwd: Optional[Path] = None,
    timeout: int = 180,
) -> Tuple[int, str, str, float]:
    t0 = time.perf_counter()
    try:
        proc = subprocess.run(
            list(cmd),
            cwd=str(cwd) if cwd else None,
            capture_output=True,
            text=True,
            timeout=timeout,
        )
        dt = time.perf_counter() - t0
        return proc.returncode, proc.stdout, proc.stderr, dt
    except subprocess.TimeoutExpired as exc:
        dt = time.perf_counter() - t0
        out = exc.stdout.decode(errors="replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
        err = exc.stderr.decode(errors="replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
        return 124, out, err + f"\n[timeout after {timeout}s]", dt


def normalize_test_stdout(stdout: str) -> Tuple[List[str], str]:
    """Normalize libtest output across rustc & silk: sort test lines and strip elapsed time."""
    test_lines: List[str] = []
    result_line = ""
    for raw in stdout.splitlines():
        line = raw.strip()
        if line.startswith("test ") and (" ... ok" in line or " ... ignored" in line or " ... FAILED" in line):
            test_lines.append(line)
        elif line.startswith("test result: "):
            result_line = re.sub(r";\s*finished in [0-9.]+s", "; finished in <T>", line)
    test_lines.sort()
    return test_lines, result_line


def verify_crate_checkouts(crates_dir: Path, selected: Sequence[CrateSpec], do_clone: bool) -> None:
    crates_dir.mkdir(parents=True, exist_ok=True)
    seen_roots: set[str] = set()
    for spec in selected:
        root_dir = spec.crate_dir.split("/")[0]
        if root_dir in seen_roots:
            continue
        seen_roots.add(root_dir)
        target = crates_dir / root_dir
        if not target.exists():
            if not do_clone:
                raise SystemExit(
                    f"Missing crate checkout {target}. Re-run with --clone or clone {spec.repo_url}"
                )
            print(f"[clone] {root_dir} <- {spec.repo_url}", flush=True)
            subprocess.run(
                ["git", "clone", "--depth", "1", spec.repo_url, str(target)],
                check=True,
            )
            rev = subprocess.check_output(
                ["git", "-C", str(target), "rev-parse", "HEAD"], text=True
            ).strip()
            if rev != spec.pinned_commit:
                subprocess.run(
                    ["git", "-C", str(target), "fetch", "--depth", "1", "origin", spec.pinned_commit],
                    check=True,
                )
                subprocess.run(
                    ["git", "-C", str(target), "checkout", "-B", "pinned", spec.pinned_commit],
                    check=True,
                )
        else:
            rev = subprocess.check_output(
                ["git", "-C", str(target), "rev-parse", "HEAD"], text=True
            ).strip()
            if rev != spec.pinned_commit:
                print(
                    f"[warn] {root_dir} is at {rev[:12]}, pinned is {spec.pinned_commit[:12]} ({spec.pinned_note})",
                    file=sys.stderr,
                )


def resolve_crate_deps_order(selected: Sequence[CrateSpec]) -> List[CrateSpec]:
    ordered: List[CrateSpec] = []
    added: set[str] = set()

    def add_with_deps(spec: CrateSpec) -> None:
        if spec.name in added:
            return
        for dep in spec.deps:
            add_with_deps(CRATE_BY_NAME[dep])
        ordered.append(spec)
        added.add(spec.name)

    for s in selected:
        add_with_deps(s)
    return ordered


def warm_silk_sysroot(
    cfg: CompilerConfig, silk_bin: Path, work_dir: Path, cache_dir: Path
) -> Tuple[bool, str, float]:
    if cfg.kind != "silk":
        return True, "", 0.0
    probe_rs = work_dir / f"sysroot_probe_{cfg.label}.rs"
    probe_bin = work_dir / f"sysroot_probe_{cfg.label}"
    probe_rs.write_text('fn main() { println!("sysroot-ok"); }\n')
    cmd = compiler_base_cmd(cfg, DEFAULT_RUSTC, silk_bin, cache_dir=cache_dir) + [
        "--edition", "2021", "-o", str(probe_bin), str(probe_rs)
    ]
    rc, _, err, dt = run_cmd(cmd, timeout=240)
    if rc != 0:
        return False, err.strip(), dt
    rrc, rout, rerr, _ = run_cmd([str(probe_bin)], timeout=30)
    if rrc != 0 or rout.strip() != "sysroot-ok":
        return False, f"probe run rc={rrc} out={rout!r} err={rerr!r}", dt
    return True, "", dt


def build_crate_rlib(
    spec: CrateSpec,
    cfg: CompilerConfig,
    crates_dir: Path,
    out_dir: Path,
    rlib_map: Dict[str, Path],
    rustc_bin: Path,
    silk_bin: Path,
    cache_dir: Optional[Path] = None,
    no_cache: bool = False,
    full_simd: bool = False,
) -> Tuple[int, str, float, Path]:
    out_rlib = out_dir / f"lib{spec.crate_name}.rlib"
    src_path = crates_dir / spec.crate_dir / spec.lib_src
    cmd = compiler_base_cmd(cfg, rustc_bin, silk_bin, cache_dir=cache_dir, no_cache=no_cache) + [
        "--crate-name", spec.crate_name,
        "--crate-type", "rlib",
        "--edition", spec.edition,
        "--cap-lints=allow",
    ]
    for feat in spec.features:
        cmd += ["--cfg", f'feature="{feat}"']
    extra = spec.simd_rlib_flags if full_simd else spec.extra_rlib_flags
    cmd += list(extra)
    if spec.deps:
        cmd += ["-L", f"dependency={out_dir}"]
    for dep in spec.deps:
        dep_spec = CRATE_BY_NAME[dep]
        cmd += ["--extern", f"{dep_spec.crate_name}={rlib_map[dep]}"]
    cmd += ["-o", str(out_rlib), str(src_path)]
    rc, _, err, dt = run_cmd(cmd, timeout=180)
    return rc, err, dt, out_rlib


def build_and_run_driver(
    spec: CrateSpec,
    cfg: CompilerConfig,
    out_dir: Path,
    rlib_map: Dict[str, Path],
    rustc_bin: Path,
    silk_bin: Path,
    cache_dir: Optional[Path] = None,
    no_cache: bool = False,
) -> Dict[str, object]:
    drv_rs = out_dir / f"driver_{spec.crate_name}.rs"
    drv_bin = out_dir / f"driver_{spec.crate_name}_{cfg.label}"
    if not drv_rs.exists():
        drv_rs.write_text(spec.driver_code.lstrip("\n"))
    cmd = compiler_base_cmd(cfg, rustc_bin, silk_bin, cache_dir=cache_dir, no_cache=no_cache) + [
        "--crate-type", "bin",
        "--edition", spec.driver_edition,
        "-L", f"dependency={out_dir}",
        "--extern", f"{spec.crate_name}={rlib_map[spec.name]}",
    ]
    for dep in spec.deps:
        dep_spec = CRATE_BY_NAME[dep]
        cmd += ["--extern", f"{dep_spec.crate_name}={rlib_map[dep]}"]
    cmd += ["-o", str(drv_bin), str(drv_rs)]
    crc, _, cerr, cdt = run_cmd(cmd, timeout=180)
    if crc != 0:
        return {"ok": False, "stage": "compile_driver", "rc": crc, "stderr": cerr, "compile_s": cdt}
    rrc, rout, rerr, rdt = run_cmd([str(drv_bin)], timeout=120)
    return {
        "ok": rrc == 0 and rerr == "",
        "stage": "run_driver",
        "rc": rrc,
        "stdout": rout,
        "stderr": rerr,
        "compile_s": cdt,
        "run_s": rdt,
    }


def build_and_run_upstream_test(
    spec: CrateSpec,
    tspec: UpstreamTestSpec,
    cfg: CompilerConfig,
    crates_dir: Path,
    out_dir: Path,
    rlib_map: Dict[str, Path],
    rustc_bin: Path,
    silk_bin: Path,
    cache_dir: Optional[Path] = None,
    full_simd: bool = False,
    skip_slow: bool = False,
) -> Dict[str, object]:
    crate_root = crates_dir / spec.crate_dir
    test_src = crate_root / tspec.rel_path
    deps_dir = out_dir / "deps"
    deps_dir.mkdir(parents=True, exist_ok=True)
    safe_tag = re.sub(r"[^A-Za-z0-9_]", "_", tspec.label or tspec.rel_path)
    test_bin = deps_dir / f"test_{spec.crate_name}_{safe_tag}_{cfg.label}"

    if tspec.needs_once_cell_example:
        ex_dir = out_dir / "examples"
        ex_dir.mkdir(parents=True, exist_ok=True)
        ex_bin = ex_dir / "reentrant_init_deadlocks"
        if not ex_bin.exists():
            ex_src = crate_root / "examples" / "reentrant_init_deadlocks.rs"
            ex_cmd = compiler_base_cmd(cfg, rustc_bin, silk_bin, cache_dir=cache_dir) + [
                "--edition", spec.edition,
                "--cfg", 'feature="std"',
                "--cap-lints=allow",
                "--extern", f"{spec.crate_name}={rlib_map[spec.name]}",
                "-o", str(ex_bin),
                str(ex_src),
            ]
            erc, _, eerr, _ = run_cmd(ex_cmd, timeout=180)
            if erc != 0:
                return {"ok": False, "stage": "compile_example", "rc": erc, "stderr": eerr}

    cmd = compiler_base_cmd(cfg, rustc_bin, silk_bin, cache_dir=cache_dir) + [
        "--test",
        "--edition", spec.edition,
        "--cap-lints=allow",
    ]
    if tspec.is_lib_tests:
        cmd += ["--crate-name", spec.crate_name]
        extra = spec.simd_rlib_flags if full_simd else spec.extra_rlib_flags
        cmd += list(extra)
    else:
        cmd += ["-L", f"dependency={out_dir}", "--extern", f"{spec.crate_name}={rlib_map[spec.name]}"]
    for feat in spec.features:
        cmd += ["--cfg", f'feature="{feat}"']
    for dep in spec.deps:
        dep_spec = CRATE_BY_NAME[dep]
        cmd += ["--extern", f"{dep_spec.crate_name}={rlib_map[dep]}"]
    cmd += ["-o", str(test_bin), str(test_src)]

    crc, _, cerr, cdt = run_cmd(cmd, timeout=180)
    if crc != 0:
        return {"ok": False, "stage": "compile_test", "rc": crc, "stderr": cerr, "compile_s": cdt}

    run_args = [str(test_bin), "--test-threads=1"]
    if skip_slow and spec.name == "once_cell" and not tspec.is_lib_tests:
        # Run all fast tests cleanly via individual filter exclusion on rustc/silk?
        # Silk's std::test treats positional args as include filters, so only run `lib` tests in --skip-slow mode.
        return {"ok": True, "skipped": True, "rc": 0, "stdout": "", "stderr": "", "compile_s": cdt, "run_s": 0.0}

    cwd = crate_root if tspec.cwd_crate_root else None
    rrc, rout, rerr, rdt = run_cmd(run_args, cwd=cwd, timeout=180)
    norm_lines, norm_res = normalize_test_stdout(rout)
    return {
        "ok": rrc == 0,
        "stage": "run_test",
        "rc": rrc,
        "stdout": rout,
        "stderr": rerr,
        "norm_lines": norm_lines,
        "norm_result": norm_res,
        "compile_s": cdt,
        "run_s": rdt,
    }


def run_negative_suite(
    configs: Sequence[CompilerConfig],
    work_dir: Path,
    rustc_bin: Path,
    silk_bin: Path,
    cache_dirs: Dict[str, Path],
) -> Tuple[int, int, List[str]]:
    passed = 0
    failed = 0
    failures: List[str] = []
    neg_dir = work_dir / "negative"
    neg_dir.mkdir(parents=True, exist_ok=True)
    for name, expected_code, src in NEGATIVE_TESTS:
        src_path = neg_dir / f"{name}.rs"
        src_path.write_text(src)
        case_ok = True
        details: List[str] = []
        for cfg in configs:
            if cfg.opt_level != "0":
                continue  # compile-fail checks are optimization-independent; check rustc, silk-direct, silk-llvm
            out_bin = neg_dir / f"{name}_{cfg.label}"
            cdir = cache_dirs.get(cfg.label)
            cmd = compiler_base_cmd(cfg, rustc_bin, silk_bin, cache_dir=cdir) + [
                "--edition", "2021", "-o", str(out_bin), str(src_path)
            ]
            rc, _, err, _ = run_cmd(cmd, timeout=60)
            if rc == 0:
                case_ok = False
                details.append(f"{cfg.label}: unexpectedly compiled (rc=0)")
            elif expected_code not in err:
                case_ok = False
                first_err = err.splitlines()[0] if err else "<empty stderr>"
                details.append(f"{cfg.label}: missing {expected_code} (got: {first_err})")
        if case_ok:
            passed += 1
        else:
            failed += 1
            failures.append(f"NEG {name} ({expected_code}): " + "; ".join(details))
    return passed, failed, failures


# ==============================================================================
# Modes
# ==============================================================================

def mode_rustc_baseline(
    selected: Sequence[CrateSpec],
    crates_dir: Path,
    rustc_bin: Path,
    full_simd: bool,
    skip_slow: bool,
    json_out: Optional[Path],
) -> int:
    ordered = resolve_crate_deps_order(selected)
    selected_names = {s.name for s in selected}
    configs = [c for c in ALL_CONFIGS if c.kind == "rustc"]

    print(f"=== rustc-baseline ({rustc_bin}) | {len(selected)} selected crates ===")
    with tempfile.TemporaryDirectory(prefix="silk-crates-baseline-") as td:
        work = Path(td)
        rlibs: Dict[str, Dict[str, Path]] = {c.label: {} for c in configs}
        driver_results: Dict[str, Dict[str, Dict[str, object]]] = {}
        test_results: Dict[str, Dict[str, Dict[str, Dict[str, object]]]] = {}
        failures: List[str] = []

        for cfg in configs:
            cdir = work / cfg.label
            cdir.mkdir(parents=True, exist_ok=True)
            for spec in ordered:
                rc, err, dt, rlib_path = build_crate_rlib(
                    spec, cfg, crates_dir, cdir, rlibs[cfg.label], rustc_bin, DEFAULT_SILK, full_simd=full_simd
                )
                if rc != 0:
                    failures.append(f"[{cfg.label}] {spec.name} rlib failed: {err.splitlines()[:3]}")
                    continue
                rlibs[cfg.label][spec.name] = rlib_path

                if spec.name not in selected_names:
                    continue

                drv = build_and_run_driver(spec, cfg, cdir, rlibs[cfg.label], rustc_bin, DEFAULT_SILK)
                driver_results.setdefault(spec.name, {})[cfg.label] = drv
                if not drv["ok"]:
                    failures.append(
                        f"[{cfg.label}] {spec.name} driver {drv['stage']} rc={drv['rc']}: {str(drv.get('stderr',''))[:300]}"
                    )

                for tspec in spec.upstream_tests:
                    tres = build_and_run_upstream_test(
                        spec, tspec, cfg, crates_dir, cdir, rlibs[cfg.label], rustc_bin, DEFAULT_SILK,
                        full_simd=full_simd, skip_slow=skip_slow,
                    )
                    test_results.setdefault(spec.name, {}).setdefault(tspec.label, {})[cfg.label] = tres
                    if not tres["ok"]:
                        failures.append(
                            f"[{cfg.label}] {spec.name}::{tspec.label} {tres['stage']} rc={tres['rc']}: {str(tres.get('stderr',''))[:300]}"
                        )

        # Verify -O0 vs -O2 identity
        for spec in selected:
            dmap = driver_results.get(spec.name, {})
            if len(dmap) == 2 and dmap["rustc-O0"]["ok"] and dmap["rustc-O2"]["ok"]:
                if (
                    dmap["rustc-O0"]["stdout"] != dmap["rustc-O2"]["stdout"]
                    or dmap["rustc-O0"]["stderr"] != dmap["rustc-O2"]["stderr"]
                    or dmap["rustc-O0"]["rc"] != dmap["rustc-O2"]["rc"]
                ):
                    failures.append(f"{spec.name}: driver stdout/stderr mismatch between rustc-O0 and rustc-O2")

            tmap = test_results.get(spec.name, {})
            for tlabel, cfgmap in tmap.items():
                if len(cfgmap) == 2 and cfgmap["rustc-O0"]["ok"] and cfgmap["rustc-O2"]["ok"]:
                    if cfgmap["rustc-O0"].get("skipped"):
                        continue
                    if (
                        cfgmap["rustc-O0"]["norm_lines"] != cfgmap["rustc-O2"]["norm_lines"]
                        or cfgmap["rustc-O0"]["norm_result"] != cfgmap["rustc-O2"]["norm_result"]
                    ):
                        failures.append(f"{spec.name}::{tlabel}: upstream test mismatch between O0 and O2")

        neg_ok, neg_fail, neg_errs = run_negative_suite([configs[0]], work, rustc_bin, DEFAULT_SILK, {})
        failures.extend(neg_errs)

        for spec in selected:
            d0 = driver_results.get(spec.name, {}).get("rustc-O0", {})
            d2 = driver_results.get(spec.name, {}).get("rustc-O2", {})
            tests_cnt = len(spec.upstream_tests)
            tests_ok = sum(
                1
                for tspec in spec.upstream_tests
                if test_results.get(spec.name, {}).get(tspec.label, {}).get("rustc-O0", {}).get("ok")
                and test_results.get(spec.name, {}).get(tspec.label, {}).get("rustc-O2", {}).get("ok")
            )
            drv_status = "PASS" if (d0.get("ok") and d2.get("ok")) else "FAIL"
            print(
                f"  [{spec.tier:7s}] {spec.name:14s} driver={drv_status}  upstream_tests={tests_ok}/{tests_cnt}  ({spec.pinned_note})",
                flush=True,
            )

        print(f"  negative compile-fail: {neg_ok}/{neg_ok + neg_fail} passed", flush=True)
        if json_out:
            json_out.write_text(
                json.dumps(
                    {
                        "mode": "rustc-baseline",
                        "failures": failures,
                        "negative_passed": neg_ok,
                        "negative_failed": neg_fail,
                    },
                    indent=2,
                )
            )
        if failures:
            print("\nFAILURES:")
            for f in failures:
                print("  -", f)
            return 1
        print("\nALL rustc-baseline checks PASSED 100%.")
        return 0


def mode_parity(
    selected: Sequence[CrateSpec],
    crates_dir: Path,
    rustc_bin: Path,
    silk_bin: Path,
    selected_configs: Sequence[CompilerConfig],
    full_simd: bool,
    skip_slow: bool,
    json_out: Optional[Path],
) -> int:
    ordered = resolve_crate_deps_order(selected)
    selected_names = {s.name for s in selected}

    print(
        f"=== parity ({len(selected)} crates across {[c.label for c in selected_configs]}) ===",
        flush=True,
    )
    with tempfile.TemporaryDirectory(prefix="silk-crates-parity-") as td:
        work = Path(td)
        cache_dirs: Dict[str, Path] = {}
        sysroot_ok: Dict[str, bool] = {}
        sysroot_err: Dict[str, str] = {}

        for cfg in selected_configs:
            if cfg.kind == "silk":
                cdir = work / f"cache_{cfg.label}"
                cdir.mkdir(parents=True, exist_ok=True)
                cache_dirs[cfg.label] = cdir
                ok, err, dt = warm_silk_sysroot(cfg, silk_bin, work, cdir)
                sysroot_ok[cfg.label] = ok
                sysroot_err[cfg.label] = err
                status = f"OK ({dt:.2f}s)" if ok else f"FAIL: {err.splitlines()[:3]}"
                print(f"  [sysroot] {cfg.label:14s}: {status}", flush=True)
            else:
                sysroot_ok[cfg.label] = True

        rlibs: Dict[str, Dict[str, Path]] = {c.label: {} for c in selected_configs}
        report_rows: Dict[str, Dict[str, str]] = {s.name: {} for s in selected}
        driver_outs: Dict[str, Dict[str, Dict[str, object]]] = {}
        test_outs: Dict[str, Dict[str, Dict[str, Dict[str, object]]]] = {}
        failures: List[str] = []

        for cfg in selected_configs:
            if not sysroot_ok[cfg.label]:
                for spec in selected:
                    report_rows[spec.name][cfg.label] = "SYSROOT_FAIL"
                failures.append(f"[{cfg.label}] sysroot build failed: {sysroot_err[cfg.label][:400]}")
                continue

            out_dir = work / f"out_{cfg.label}"
            out_dir.mkdir(parents=True, exist_ok=True)
            cdir = cache_dirs.get(cfg.label)

            for spec in ordered:
                if any(dep not in rlibs[cfg.label] for dep in spec.deps):
                    if spec.name in selected_names:
                        report_rows[spec.name][cfg.label] = "DEP_FAIL"
                    continue
                rc, err, _, rlib_path = build_crate_rlib(
                    spec, cfg, crates_dir, out_dir, rlibs[cfg.label], rustc_bin, silk_bin,
                    cache_dir=cdir, full_simd=full_simd,
                )
                if rc != 0:
                    if spec.name in selected_names:
                        report_rows[spec.name][cfg.label] = "RLIB_FAIL"
                    failures.append(
                        f"[{cfg.label}] {spec.name} rlib failed (rc={rc}): "
                        + " | ".join(err.splitlines()[:4])
                    )
                    continue
                rlibs[cfg.label][spec.name] = rlib_path
                if spec.name not in selected_names:
                    continue

                drv = build_and_run_driver(
                    spec, cfg, out_dir, rlibs[cfg.label], rustc_bin, silk_bin, cache_dir=cdir
                )
                driver_outs.setdefault(spec.name, {})[cfg.label] = drv
                if not drv["ok"]:
                    report_rows[spec.name][cfg.label] = f"DRV_{drv['stage'].upper()}"
                    failures.append(
                        f"[{cfg.label}] {spec.name} {drv['stage']} rc={drv['rc']}: "
                        + " | ".join(str(drv.get("stderr", "")).splitlines()[:4])
                    )
                    continue

                all_tests_ok = True
                for tspec in spec.upstream_tests:
                    tres = build_and_run_upstream_test(
                        spec, tspec, cfg, crates_dir, out_dir, rlibs[cfg.label],
                        rustc_bin, silk_bin, cache_dir=cdir, full_simd=full_simd, skip_slow=skip_slow,
                    )
                    test_outs.setdefault(spec.name, {}).setdefault(tspec.label, {})[cfg.label] = tres
                    if not tres["ok"]:
                        all_tests_ok = False
                        failures.append(
                            f"[{cfg.label}] {spec.name}::{tspec.label} {tres['stage']} rc={tres['rc']}: "
                            + " | ".join(str(tres.get("stderr", "")).splitlines()[:4])
                        )
                report_rows[spec.name][cfg.label] = "PASS" if all_tests_ok else "TEST_FAIL"

        # Parity comparison against rustc-O0 / rustc-O2 reference
        ref_cfg = next((c.label for c in selected_configs if c.kind == "rustc"), None)
        if ref_cfg:
            for spec in selected:
                dmap = driver_outs.get(spec.name, {})
                ref_drv = dmap.get(ref_cfg)
                if ref_drv and ref_drv.get("ok"):
                    for cfg in selected_configs:
                        cand = dmap.get(cfg.label)
                        if cand and cand.get("ok"):
                            if (
                                cand["stdout"] != ref_drv["stdout"]
                                or cand["stderr"] != ref_drv["stderr"]
                                or cand["rc"] != ref_drv["rc"]
                            ):
                                report_rows[spec.name][cfg.label] = "OUTPUT_MISMATCH"
                                failures.append(
                                    f"[{cfg.label}] {spec.name} driver stdout/stderr/rc mismatch vs {ref_cfg}"
                                )
                tmap = test_outs.get(spec.name, {})
                for tlabel, cfgmap in tmap.items():
                    ref_t = cfgmap.get(ref_cfg)
                    if ref_t and ref_t.get("ok") and not ref_t.get("skipped"):
                        for cfg in selected_configs:
                            cand = cfgmap.get(cfg.label)
                            if cand and cand.get("ok") and not cand.get("skipped"):
                                if (
                                    cand["norm_lines"] != ref_t["norm_lines"]
                                    or cand["norm_result"] != ref_t["norm_result"]
                                    or cand["rc"] != ref_t["rc"]
                                ):
                                    report_rows[spec.name][cfg.label] = "TEST_MISMATCH"
                                    failures.append(
                                        f"[{cfg.label}] {spec.name}::{tlabel} test result mismatch vs {ref_cfg}: "
                                        f"{cand['norm_result']} vs {ref_t['norm_result']}"
                                    )

        neg_ok, neg_fail, neg_errs = run_negative_suite(
            selected_configs, work, rustc_bin, silk_bin, cache_dirs
        )
        failures.extend(neg_errs)

        # Print summary matrix
        hdr = f"{'crate':14s} " + " ".join(f"{c.label:>14s}" for c in selected_configs)
        print("\n" + hdr)
        print("-" * len(hdr))
        for spec in selected:
            cells = " ".join(f"{report_rows[spec.name].get(c.label, 'SKIP'):>14s}" for c in selected_configs)
            print(f"{spec.name:14s} {cells}")
        print(f"\nNegative compile-fail: {neg_ok}/{neg_ok + neg_fail} passed")

        if json_out:
            json_out.write_text(
                json.dumps(
                    {
                        "mode": "parity",
                        "sysroot_ok": sysroot_ok,
                        "sysroot_err": sysroot_err,
                        "matrix": report_rows,
                        "negative_passed": neg_ok,
                        "negative_failed": neg_fail,
                        "failures": failures,
                    },
                    indent=2,
                )
            )
        if failures:
            print(f"\nPARITY FAILURES ({len(failures)}):")
            for f in failures[:60]:
                print("  -", f)
            if len(failures) > 60:
                print(f"  ... ({len(failures) - 60} more)")
            return 1
        print("\nALL parity checks PASSED 100%.")
        return 0


def mode_bench(
    selected: Sequence[CrateSpec],
    crates_dir: Path,
    rustc_bin: Path,
    silk_bin: Path,
    selected_configs: Sequence[CompilerConfig],
    full_simd: bool,
    runs: int,
    json_out: Optional[Path],
) -> int:
    ordered = resolve_crate_deps_order(selected)
    selected_names = {s.name for s in selected}

    print(
        f"=== bench ({len(selected)} crates, runs={runs}, configs={[c.label for c in selected_configs]}) ===",
        flush=True,
    )
    with tempfile.TemporaryDirectory(prefix="silk-crates-bench-") as td:
        work = Path(td)
        cache_dirs: Dict[str, Path] = {}
        sysroot_ok: Dict[str, bool] = {}

        for cfg in selected_configs:
            if cfg.kind == "silk":
                cdir = work / f"cache_{cfg.label}"
                cdir.mkdir(parents=True, exist_ok=True)
                cache_dirs[cfg.label] = cdir
                ok, err, dt = warm_silk_sysroot(cfg, silk_bin, work, cdir)
                sysroot_ok[cfg.label] = ok
                print(f"  [warm sysroot] {cfg.label:14s}: {'OK' if ok else 'FAIL'} ({dt*1000:.1f}ms) {err.splitlines()[:1]}", flush=True)
            else:
                sysroot_ok[cfg.label] = True

        timings: Dict[str, Dict[str, Dict[str, Optional[float]]]] = {s.name: {} for s in selected}

        for cfg in selected_configs:
            if not sysroot_ok[cfg.label]:
                continue
            out_dir = work / f"out_{cfg.label}"
            out_dir.mkdir(parents=True, exist_ok=True)
            rlib_map: Dict[str, Path] = {}
            cdir = cache_dirs.get(cfg.label)

            for spec in ordered:
                if any(dep not in rlib_map for dep in spec.deps):
                    continue
                cold_times: List[float] = []
                warm_times: List[float] = []
                last_rc = 0
                for _ in range(runs):
                    rc, _, dt, rlib_path = build_crate_rlib(
                        spec, cfg, crates_dir, out_dir, rlib_map, rustc_bin, silk_bin,
                        cache_dir=cdir, no_cache=(cfg.kind == "silk"), full_simd=full_simd,
                    )
                    last_rc = rc
                    if rc != 0:
                        break
                    rlib_map[spec.name] = rlib_path
                    cold_times.append(dt * 1000.0)
                if last_rc != 0:
                    if spec.name in selected_names:
                        timings[spec.name][cfg.label] = {"cold_ms": None, "warm_ms": None}
                    continue

                if cfg.kind == "silk":
                    # Prime warm cache once, then measure warm rebuilds
                    _, _, _, _ = build_crate_rlib(
                        spec, cfg, crates_dir, out_dir, rlib_map, rustc_bin, silk_bin,
                        cache_dir=cdir, no_cache=False, full_simd=full_simd,
                    )
                    for _ in range(runs):
                        rc2, _, dt2, _ = build_crate_rlib(
                            spec, cfg, crates_dir, out_dir, rlib_map, rustc_bin, silk_bin,
                            cache_dir=cdir, no_cache=False, full_simd=full_simd,
                        )
                        if rc2 == 0:
                            warm_times.append(dt2 * 1000.0)

                if spec.name in selected_names:
                    timings[spec.name][cfg.label] = {
                        "cold_ms": min(cold_times) if cold_times else None,
                        "warm_ms": min(warm_times) if warm_times else None,
                    }

        print("\nCompile Time Summary (min ms over runs; cold uses pre-warmed sysroot + --no-cache):")
        print(f"{'crate':14s} | {'rustc-O0':>9s} {'rustc-O2':>9s} | {'silk-D0(c/w)':>16s} {'silk-D2(c/w)':>16s} | {'silk-L0(c/w)':>16s} {'silk-L2(c/w)':>16s} | {'D2/R2':>7s} {'L2/R2':>7s}")
        print("-" * 116)
        for spec in selected:
            t = timings[spec.name]
            def fmt_ms(k: str) -> str:
                v = t.get(k, {}).get("cold_ms")
                return f"{v:7.1f}ms" if v is not None else "     FAIL"

            def fmt_cw(k: str) -> str:
                d = t.get(k, {})
                c, w = d.get("cold_ms"), d.get("warm_ms")
                if c is None:
                    return "            FAIL"
                w_str = f"{w:.1f}" if w is not None else "-"
                return f"{c:6.1f}/{w_str:>6s}ms"

            r2 = t.get("rustc-O2", {}).get("cold_ms")
            d2 = t.get("silk-direct-O2", {}).get("cold_ms")
            l2 = t.get("silk-llvm-O2", {}).get("cold_ms")
            sp_d2 = f"{(r2 / d2):6.2f}x" if (r2 and d2) else "      -"
            sp_l2 = f"{(r2 / l2):6.2f}x" if (r2 and l2) else "      -"
            print(
                f"{spec.name:14s} | {fmt_ms('rustc-O0')} {fmt_ms('rustc-O2')} | "
                f"{fmt_cw('silk-direct-O0')} {fmt_cw('silk-direct-O2')} | "
                f"{fmt_cw('silk-llvm-O0')} {fmt_cw('silk-llvm-O2')} | {sp_d2} {sp_l2}"
            )

        if json_out:
            json_out.write_text(json.dumps({"mode": "bench", "timings": timings}, indent=2))
    return 0


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument(
        "--mode",
        choices=["rustc-baseline", "parity", "bench"],
        default="rustc-baseline",
    )
    p.add_argument("--crates-dir", type=Path, default=DEFAULT_CRATES_DIR)
    p.add_argument("--rustc", type=Path, default=DEFAULT_RUSTC)
    p.add_argument("--silk", type=Path, default=DEFAULT_SILK)
    p.add_argument("--tier", choices=["all", "tier1", "tier2", "stretch"], default="all")
    p.add_argument("--crates", type=str, default="", help="Comma-separated subset of crate names")
    p.add_argument(
        "--compilers",
        type=str,
        default="",
        help="Comma-separated subset of configs (rustc-O0,rustc-O2,silk-direct-O0,silk-direct-O2,silk-llvm-O0,silk-llvm-O2)",
    )
    p.add_argument("--clone", action="store_true", help="Clone any missing crate checkouts")
    p.add_argument("--full-simd", action="store_true", help="Compile crc32fast/memchr without -C target-feature=-sse2")
    p.add_argument("--skip-slow", action="store_true", help="Skip multi-second stress tests like once_cell/tests/it")
    p.add_argument("--runs", type=int, default=3, help="Benchmark repetitions per crate/config")
    p.add_argument("--json-out", type=Path, default=None)
    return p.parse_args()


def main() -> int:
    args = parse_args()

    selected: List[CrateSpec] = []
    if args.crates:
        wanted = [x.strip() for x in args.crates.split(",") if x.strip()]
        for w in wanted:
            if w not in CRATE_BY_NAME:
                raise SystemExit(f"Unknown crate '{w}'. Available: {', '.join(CRATE_BY_NAME)}")
            selected.append(CRATE_BY_NAME[w])
    else:
        for spec in CRATES:
            if args.tier == "all" or spec.tier == args.tier:
                selected.append(spec)

    if args.compilers:
        cmap = {c.label: c for c in ALL_CONFIGS}
        wanted_c = [x.strip() for x in args.compilers.split(",") if x.strip()]
        configs = []
        for w in wanted_c:
            if w not in cmap:
                raise SystemExit(f"Unknown compiler config '{w}'. Available: {', '.join(cmap)}")
            configs.append(cmap[w])
    else:
        configs = list(ALL_CONFIGS)

    verify_crate_checkouts(args.crates_dir, resolve_crate_deps_order(selected), do_clone=args.clone)

    if args.mode == "rustc-baseline":
        return mode_rustc_baseline(
            selected, args.crates_dir, args.rustc, args.full_simd, args.skip_slow, args.json_out
        )
    if args.mode == "parity":
        return mode_parity(
            selected, args.crates_dir, args.rustc, args.silk, configs, args.full_simd, args.skip_slow, args.json_out
        )
    return mode_bench(
        selected, args.crates_dir, args.rustc, args.silk, configs, args.full_simd, args.runs, args.json_out
    )


if __name__ == "__main__":
    sys.exit(main())
