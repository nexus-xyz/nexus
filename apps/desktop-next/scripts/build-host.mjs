// Builds nexus-host (the local service) from this repository, in release mode, and copies it to
// resources/bin, where electron-builder picks it up. NEXUS_REPO names another checkout,
// such as one at the commit that src/shared/nexus-kit/README.md names.
// Uses mold and sccache when they are installed.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, rmSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = process.env.NEXUS_REPO ?? join(app, '..', '..')
if (!existsSync(join(root, 'crates', 'nexus-host'))) throw new Error(`no nexus checkout at ${root}; set NEXUS_REPO`)
const has = (bin) => {
  try {
    execFileSync(process.platform === 'win32' ? 'where' : 'which', [bin], { stdio: 'ignore' })
    return true
  } catch {
    return false
  }
}

const env = { ...process.env, CARGO_PROFILE_RELEASE_DEBUG: '0' }
if (has('sccache')) env.RUSTC_WRAPPER = 'sccache'
if (process.platform === 'linux' && has('mold')) env.RUSTFLAGS = `${env.RUSTFLAGS ?? ''} -C link-arg=-fuse-ld=mold`.trim()

execFileSync('cargo', ['build', '-p', 'nexus-host', '--release'], { cwd: root, env, stdio: 'inherit' })

const name = process.platform === 'win32' ? 'nexus-host.exe' : 'nexus-host'
const built = join(process.env.CARGO_TARGET_DIR ?? join(root, 'target'), 'release', name)
if (!existsSync(built)) throw new Error(`no ${built}`)
mkdirSync(join(app, 'resources', 'bin'), { recursive: true })
// Without the mark of a fetched one it counts as yours (scripts/get.mjs).
rmSync(join(app, 'resources', 'bin', `${name}.version`), { force: true })
copyFileSync(built, join(app, 'resources', 'bin', name))
console.log(`copied ${name} to resources/bin`)
