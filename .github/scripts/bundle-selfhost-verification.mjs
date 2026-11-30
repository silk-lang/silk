import { readFile, mkdir, writeFile } from 'node:fs/promises'
import { createRequire, isBuiltin } from 'node:module'
import { relative, resolve } from 'node:path'
const { build } = createRequire(new URL('../../package.json', import.meta.url))('esbuild')

// Writes `.scratch/selfhost-verification.mjs`, the formatter verification that selfhost CI builds
// from its own checkout with installed dependencies. The corpus has its own `ci` tasks.
if (process.argv.length > 2) throw new Error('Usage: bundle-selfhost-verification.mjs')

const repository = resolve('.')

const runner = (imports, dispatch) => `
  import { realpathSync } from 'node:fs'
  import { pathToFileURL } from 'node:url'
  import * as Effect from 'effect/Effect'
  import * as NodeRuntime from '@effect/platform-node/NodeRuntime'
  import * as NodeServices from '@effect/platform-node/NodeServices'
  ${imports}
  if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
    const args = process.argv.slice(2)
    ${dispatch}
  }
`

const harness = runner(
  `
  import * as Verification from './compiler/scripts/FormatterVerification.js'
  `,
  `
  if (args.length > 0) throw new Error('Usage: selfhost-verification.mjs')
  NodeRuntime.runMain(Verification.runConfigured().pipe(Effect.provide(NodeServices.layer)))
  `,
)

const bundle = async (contents, sourcefile, outfile) => {
  const result = await build({
    stdin: { contents, resolveDir: repository, sourcefile, loader: 'js' },
    outfile,
    bundle: true,
    nodePaths: [resolve('node_modules')],
    splitting: false,
    platform: 'node',
    format: 'esm',
    target: 'node24',
    metafile: true,
    write: false,
    banner: {
      js: "import { createRequire as selfhostCreateRequire } from 'node:module'; import { pathToFileURL as selfhostPathToFileURL } from 'node:url'; const require = selfhostCreateRequire(import.meta.url); const selfhostRepositoryUrl = selfhostPathToFileURL(process.cwd() + '/');",
    },
    plugins: [
      {
        name: 'repository-source-urls',
        setup(build) {
          build.onLoad({ filter: /\.m?[jt]s$/ }, async ({ path }) => {
            if (path.includes('/node_modules/')) return undefined
            const source = await readFile(path, 'utf8')
            // The corpus, its fixtures and live stdlib lookups retain their original source
            // locations when the bundle is downloaded into a different checkout or directory.
            return {
              contents: source.replaceAll(
                'import.meta.url',
                `new URL(${JSON.stringify(relative(repository, path))}, selfhostRepositoryUrl).href`,
              ),
              loader: path.endsWith('.ts') ? 'ts' : 'js',
            }
          })
        },
      },
    ],
  })
  if (result.outputFiles.length !== 1) throw new Error(`Expected one bundle for ${sourcefile}`)
  for (const output of Object.values(result.metafile.outputs)) {
    for (const dependency of output.imports) {
      if (!dependency.external || !isBuiltin(dependency.path))
        throw new Error(`Unbundled verification dependency: ${dependency.path}`)
    }
  }
  await mkdir('.scratch', { recursive: true })
  for (const output of result.outputFiles) await writeFile(output.path, output.contents)
}

await bundle(harness, 'selfhost-verification.mjs', '.scratch/selfhost-verification.mjs')
