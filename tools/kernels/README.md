# Kernels

32 small, ordinary C loops (matrix products, filters, sorts, hashes, text
scans, table lookups, ...) used as controls when an optimizer rule is chosen.
They are not benchmarks anyone publishes; a rule is decided on programs like
these, and the benchmark applications are only checked afterwards.

From the Silk repository root, build the checker with the current compiler.

```sh
silk -o /tmp/check-kernels tools/kernels/check.silk
/tmp/check-kernels path/to/silk
/tmp/check-kernels old/silk new/silk
OPT=-O3 /tmp/check-kernels path/to/silk
```

The checker runs `gcc -O0` for independent reference output and measures
instruction counts with Valgrind's Callgrind tool. Each column subtracts
the corresponding program's fill-and-hash cost. With two compilers, each
percentage is the change from the first to the second. Run this comparison
manually when investigating optimizer changes.

## Pass runs kept because of an application

"Clear up less often in release code for x86-64" left out every pass run that
these kernels, the small control programs and the compiler itself did not
need. Three runs looked unneeded there, yet stayed, because an application
check got slower without them:

- predicting decided branches in the last common round (gbbench +1.3 %),
- the first simplification of the last common round (gbbench +0.7 %),
- the simplification before the numbering after unrolling (imagebench, Silk
  pipeline, +3.6 %).

No run was removed because of an application.
