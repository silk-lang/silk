# effect-compiler

An ahead-of-time compiler for projects that use version 4 of the npm library
[`effect`](https://effect.website). It reads the JavaScript and TypeScript modules of a directory and
writes JavaScript modules that behave the same with less work at run time. It is written in Silk.

It does three things:

- Compiles the generators given to `Effect.gen`, `Effect.fn` and `Effect.fnUntraced` to step functions,
  and simplifies other uses of the library (`pipe`, `Match`, `Option`, constant schemas) where that is safe.
- Removes TypeScript types, so no other compiler is needed to run the output.
- Copies everything else byte for byte, comments and formatting included.

`DESIGN.md` describes how it works and the rules each rewrite follows.

## Use

```sh
silk build -m effect-compiler -O2          # from the root of the Silk repository
effect-compiler/.silk-cache/out/effect-compiler src --out-dir dist
```

Every `.ts`, `.mts`, `.cts`, `.tsx`, `.js`, `.mjs` and `.jsx` file below `src` is written to the same place
below `dist`. Dot files, `node_modules`, the output directory and symbolic links are skipped, and
declaration files are not compiled. The output directory may be inside the source directory, but may not
be or contain it.

| Source | Output | |
| --- | --- | --- |
| `.ts`, `.mts`, `.cts` | `.js`, `.mjs`, `.cjs` | |
| `.tsx` | `.jsx` | JSX is kept, as with `"jsx": "preserve"` |
| `.js`, `.mjs`, `.jsx` | unchanged | |

Relative imports of TypeScript files are renamed to match, with the rules of TypeScript's
`rewriteRelativeImportExtensions`: `./a.ts` becomes `./a.js`, while `./a` and `./a.js` stay. Computed `import()`
specifiers in TypeScript files are renamed when they run.

Output that needs it imports `_effect-runtime.mjs`, which is written once at the top of the output
directory and has to be shipped with it.

| Option | |
| --- | --- |
| `-o`, `--out-dir DIR` | Output directory, `dist` by default |
| `--source-map` | Write a version 3 source map beside each output |
| `--copy` | Also copy files that are not compiled |
| `--copy-unparsed` | Copy JavaScript files with syntax errors instead of failing. TypeScript always fails |
| `--relaxed-scheduling` | Also combine operations, which moves the points where long-running fibers yield to each other |
| `--explain` | Print each rewrite, each rejected one with the reason, and totals |
| `-c`, `--check` | Compile without writing anything |
| `-j`, `--jobs N` | Worker threads, one per core by default |
| `--effect-version V` | Version of effect, instead of looking in `node_modules` |
| `--cache-dir DIR`, `--no-cache` | Where to cache results, or not at all |

A file with the comment `// @effect-compiler off` before its first statement only loses its types.

Exit status: 0 when every file was written, 1 when some file failed (the others are still written), 2 when
the request itself is wrong, for example two sources with the same output path. Errors are printed as
`path:line:column: message`. A bug in the compiler itself stops it with `path: internal compiler error`; the comment
above keeps most of them away from that file until it is fixed.

### Cache

Results are kept in `node_modules/.cache/effect-compiler`, beside the installed `effect`. An entry is used only
if the compiler, the options, the path and the content of the source are the same. Deleting the
directory is always safe.

## Guarantees

With default options a program keeps its results, failures and causes, order of side effects,
finalizers, interruption, services, spans, module initialisation order, and the exact places where fibers
yield to each other. Code that cannot be proven safe to change is left as it is.

These may differ:

- the text of stack frames, and `toString` or `inspect` output of an effect. Frames in a compiled generator show
  the name of your generator, or else of the variable, property or method it belongs to, where an anonymous generator
  has no name. The `next` frame of a generator that was moved but not compiled can show a suffix, as in
  `loadUser$1.next`. On Bun its own frame does too. With `--source-map`, maps carry the original names for bundles
- on Bun, the `name` of a function made by `Effect.fnUntraced`: that of its variable instead of an empty one
- how often a custom `Scheduler.shouldYield` or `Tracer.context` hook is called
- code whose property getters interrupt the fiber that evaluates them
- when a call of the library throws that is given values its types forbid

With `--relaxed-scheduling`, stages such as `Effect.map`, `Effect.tap` with an `Effect.sync`, and `Effect.as` that
follow each other become one function, `Effect.all` of up to four effects in a literal runs without a loop, and
neighbouring `Effect.provideService` change the context once. A fiber lets others run after 2048 operations, so with
fewer operations it does so at another point of the program. Fibers that never run that long without waiting behave
as before. Besides that, only one more thing can be told apart: `Effect.exit(Effect.as(x, value))` may give a new
`Exit` object with the same value for each run.

## Limits

- Generators are only compiled for versions of effect the runtime helper was verified with. The compiler
  looks for the installed version from the source directory upwards. For another version, or a project
  with more than one copy of effect, it prints a warning and applies only rewrites that use effect's public API.
- Modules are compiled one at a time. Types are not checked, and nothing is known about values imported from other files.
- TypeScript is handled as with `isolatedModules`. `tsconfig.json` is not read: path aliases stay as they are.
- `.cts` files with `import` or `export` declarations are errors, since converting them to CommonJS is not
  supported. `.cjs` files are not compiled; use `--copy`.
- Parameter decorators are errors. Other decorators are kept as written, so the runtime or a later build step has to
  support them.
- Relative paths outside imports, such as `new URL("./worker.ts", import.meta.url)`, are not renamed.

## Benchmarks

<!-- LEAD: insert results here, with machine, node version, effect version and options. -->
_Not measured yet._

## Testing

```sh
silk test -m effect-compiler --target unit_tests
silk test -m effect-compiler --target e2e_tests
```

The unit tests need nothing but Silk. The end-to-end tests compile the programs in `tests/fixtures` and compare
what each prints before and after under node. They need Node.js 22.18 or later and npm, and install `effect`
in `tests` on the first run.
