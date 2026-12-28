import { execFileSync, spawnSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, rmSync } from 'node:fs'
import { join } from 'node:path'

// Builds the made-up server of the core protocol from this checkout, for who changes it
// (crates/nexus-protocol-fake). `npm run get` fetches the
// one that this app is made for, without Rust. What is built here wins until `npm run get -- --again`.
const app = join(import.meta.dirname, '..', '..')
const repo = process.env.NEXUS_REPO ?? join(app, '..', '..')
if (!existsSync(join(repo, 'crates', 'nexus-protocol-fake'))) throw new Error(`No made-up server in ${repo}. Set NEXUS_REPO, or fetch a built one with \`npm run get\`.`)
const windows = process.platform === 'win32'
const has = (program: string) => spawnSync(windows ? 'where' : 'which', [program], { stdio: 'ignore' }).status === 0
const target = process.env.CARGO_TARGET_DIR ?? join(repo, 'target')
const cargo = ['cargo', 'build', '--locked', '-j4', '-p', 'nexus-protocol-fake', '--example', 'serve']
const [program, ...words] = has('nice') && !windows ? ['nice', '-n', '10', ...cargo] : cargo
execFileSync(program!, words, {
  cwd: repo,
  stdio: 'inherit',
  env: {
    ...(has('sccache') && { RUSTC_WRAPPER: 'sccache' }),
    ...(process.platform === 'linux' && has('mold') && { RUSTFLAGS: '-C link-arg=-fuse-ld=mold' }),
    CARGO_PROFILE_DEV_DEBUG: '0',
    ...process.env,
    CARGO_TARGET_DIR: target,
  },
})
const name = windows ? 'serve.exe' : 'serve'
mkdirSync(join(app, '.fake'), { recursive: true })
// Without the mark of a fetched one it counts as yours (scripts/get.mjs).
rmSync(join(app, '.fake', `${name}.version`), { force: true })
copyFileSync(join(target, 'debug', 'examples', name), join(app, '.fake', name))
