// Builds nexus-host (the local service) in release mode and copies it to resources/bin, where electron-builder
// picks it up. Uses mold and sccache when they are installed.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const app = dirname(dirname(fileURLToPath(import.meta.url)))
const root = join(app, '..', '..')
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
const built = join(root, 'target', 'release', name)
if (!existsSync(built)) throw new Error(`no ${built}`)
mkdirSync(join(app, 'resources', 'bin'), { recursive: true })
copyFileSync(built, join(app, 'resources', 'bin', name))
console.log(`copied ${name} to resources/bin`)
