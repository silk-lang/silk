"""gen.py DIR: writes the test programs. Each NAME/main.silk is one program; `mods` has 40 modules."""
import os, sys
out = sys.argv[1]
MAIN = "fn main() -> i32 { return 0 }\n"
P = "pub struct P { pub a: i32, pub c: [4]i32 }\n"
def put(name, text, file="main"):
    os.makedirs(f"{out}/{name}", exist_ok=True)
    open(f"{out}/{name}/{file}.silk", "w").write(text)
def one(sig, line, n): return P + f"pub fn h({sig}) -> i32 {{\n  var s = 0\n" + line * n + "  return s\n}\n" + MAIN
for n in (1, 500, 2000):
    put(f"str{n}", one("x: str, u: usize", "  s += @cast<i32>(x[u])\n", n))
    put(f"field{n}", one("p: &P, u: usize", "  s += p.c[u]\n", n))
    put(f"slice{n}", one("x: &[i32], u: usize", "  s += x[u]\n", n))
    put(f"plain{n}", one("p: &P, u: usize", "  s += p.a\n", n))
put("fieldvar2000", P + "pub fn h(p: &P, u: usize) -> i32 {\n  var s = 0\n" + "".join(f"  s += p.c[u + {j}]\n" for j in range(2000)) + "  return s\n}\n" + MAIN)
put("small2000", "".join(f"pub fn read{j}(x: &[i32], i: usize) -> i32 {{ return x[i] + x[i + {j}] }}\n" for j in range(2000)) + MAIN)
for j in range(40):
    im = list(range(max(0, j - 4), j))
    put("mods", "".join(f"import m{i}\n" for i in im) + "".join(
        f"pub fn a{j}_{k}(x: &[i32], i: usize) -> i32 {{\n  var t = x[i] * {k}\n  for (var q = 0usize; q < x.len; q++) {{ t += x[q] }}\n  return t"
        + "".join(f" + m{i}.a{i}_{k}(x, i)" for i in im[-1:]) + "\n}\n" for k in range(4)), f"m{j}")
put("mods", "import m39\nfn main() -> i32 {\n  const x: [3]i32 = { 1, 2, 3 }\n  return m39.a39_1(&x, 1) & 7\n}\n")
