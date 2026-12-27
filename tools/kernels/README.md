# Kernels

32 small, ordinary C loops (matrix products, filters, sorts, hashes, text
scans, table lookups, ...) used as controls when an optimizer rule is chosen.
They are not benchmarks anyone publishes; a rule is decided on programs like
these, and the benchmark applications are only checked afterwards.

    tools/kernels/check.py path/to/silk              # right results, instruction counts
    tools/kernels/check.py old/silk new/silk         # change from old to new
    OPT=-O3 tools/kernels/check.py path/to/silk      # another level

Needs `gcc` (its -O0 build is the reference) and `valgrind`. Python, because
the script only starts those two programs and compares what they print. It is
a tool to run by hand; no suite or CI step runs it.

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
