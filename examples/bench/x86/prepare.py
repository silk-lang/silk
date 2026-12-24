"""Generate native entry points for the shared Wasm benchmark kernels."""
import ast, json, re, sys
from pathlib import Path
src = Path(__file__).resolve().parent.parent/'wasm'
out = Path(sys.argv[1])
s = (src/'bench.mjs').read_text().split('const suites = {')[1].split('\n}')[0]
suites = ast.literal_eval('{'+re.sub(r'^(  )(\w+):', r"\1'\2':", s, flags=re.M)+'}')
for suite, tasks in suites.items():
    root = out/suite
    root.mkdir(exist_ok=True, parents=True)
    code = (src/suite/'main.silk').read_text().replace('import std.wasm.memory','')
    code = code.split('fn main()')[0]
    code += r'''
extern fn clock_gettime(id: i32, ts: *void) -> i32
extern fn printf(fmt: *const char, ...) -> i32

fn now() -> u64 {
  var t: [2]u64 = {}
  unsafe { _ = clock_gettime(1, &mut t) }
  return t[0]*1000000000 + t[1]
}
fn main() -> i32 {
  var bytes: [131072]u8 = {}
  var digits: [131072]u8 = {}
  var seed: u32 = 634721
  for (var i: usize = 0; i < 131072; i++) {
    seed = seed * 1664525 + 1013904223
    var x = @cast<u8>(seed >> 24)
    bytes[i] = x
    digits[i] = x < 48 ? 10 : 48 + x % 10
  }
  unsafe {
'''
    for i, (name, n, reps) in enumerate(tasks):
        array = 'digits' if name == 'Decimal parsing' else 'bytes'
        code += f'''    {{
      var start = now()
      var result = run({i}, &{array}[0], {n}, {reps})
      var elapsed = now() - start
      _ = printf("%u %u %llu\\n", @cast<u32>({i}), result, elapsed)
    }}
'''
    (root/'main.silk').write_text(code+'  }\n  return 0\n}\n')
(out/'tasks.json').write_text(json.dumps(suites,indent=2))
