import { spawn } from 'node:child_process'
import { resolve } from 'node:path'

// `npm run check`: everything that must be green before a commit, side by side. Only what fails says more than a line.
// `npm run check -- types lint`: only the parts whose name begins so. CI runs each on a computer of its own.

// The copies of this repository share node_modules, so what belongs to one copy is kept in its own out/.
const parts: Record<string, string[]> = {
  'types: page': ['tsc', '-p', 'tsconfig.web.json', '--noEmit', '--incremental', '--tsBuildInfoFile', 'out/.cache/web.json'],
  'types: node': ['tsc', '-p', 'tsconfig.node.json', '--noEmit', '--incremental', '--tsBuildInfoFile', 'out/.cache/node.json'],
  lint: ['eslint', '.', '--cache', '--cache-location', 'node_modules/.cache/eslint/', '--max-warnings', '0'],
  tests: ['vitest', 'run', '--reporter=dot'],
  'website build': ['vite', 'build', '-c', 'vite.site.config.ts', '--logLevel', 'error', '--outDir', resolve('out/.cache/site')],
  'draws and size': ['tsx', 'dev/draws.ts'],
  'website asks once': ['tsx', 'dev/site/load.ts'],
}

const asked = process.argv.slice(2)
const chosen = Object.entries(parts).filter(([name]) => asked.length === 0 || asked.some((word) => name.startsWith(word)))
if (chosen.length === 0) throw new Error(`No part begins with ${asked.join(', ')}: ${Object.keys(parts).join(', ')}`)

const start = performance.now()
const results = await Promise.all(
  chosen.map(
    ([name, [bin, ...args]]) =>
      new Promise<boolean>((done) => {
        // On Windows those are .cmd files, which only a shell starts.
        const windows = process.platform === 'win32'
        const child = spawn(windows ? `node_modules\\.bin\\${bin}.cmd` : `node_modules/.bin/${bin}`, windows ? args.map((word) => `"${word}"`) : args, { shell: windows, env: { ...process.env, FORCE_COLOR: '1' } })
        let said = ''
        child.stdout.on('data', (chunk) => (said += chunk))
        child.stderr.on('data', (chunk) => (said += chunk))
        child.on('close', (code) => {
          console.log(`${code === 0 ? '✓' : '✗'} ${name} (${((performance.now() - start) / 1000).toFixed(1)} s)${code === 0 ? '' : `\n${said}`}`)
          done(code === 0)
        })
      }),
  ),
)
process.exit(results.every(Boolean) ? 0 : 1)
