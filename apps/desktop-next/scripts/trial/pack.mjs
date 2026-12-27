// For the check of updates (scripts/updates.mjs): packs two throwaway versions with a made-up certificate, and copies of the second
// one that no app may take. After it: trial/older is the app to start from, trial/feeds has `good` and `bad-<why>`.
import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { basename, join } from 'node:path'
import { writeFeed } from '../release/feed.mjs'
import { madeUpKey, signWith, statement, sum } from '../release/statement.mjs'

const [OLD, NEW] = ['0.0.1-beta.1', '0.0.1-beta.2']
const { platform } = process
const [ours, another] = [madeUpKey(), madeUpKey()]
const run = (program, ...words) => execFileSync(program, words, { stdio: 'inherit' })
const feeds = join('trial', 'feeds')

function pack(version, ...targets) {
  rmSync('dist', { recursive: true, force: true })
  execFileSync(process.execPath, ['node_modules/electron-builder/cli.js', '--config', 'electron-builder.release.cjs', '--publish', 'never', ...targets], {
    stdio: 'inherit',
    env: { ...process.env, NEXUS_BUILD_VERSION: version, NEXUS_SIGNING: 'trial', NEXUS_FEED: 'http://127.0.0.1:47831/beta/0.0.0-beta.1', NEXUS_UPDATER_KEYS: ours.public },
  })
}
const files = (shape) => readdirSync('dist').filter((name) => shape.test(name)).map((name) => join('dist', name))
const into = (folder, paths) => {
  mkdirSync(folder, { recursive: true })
  for (const path of paths) copyFileSync(path, join(folder, basename(path)))
}
async function offer(name, paths, key = ours) {
  into(join(feeds, name), paths)
  for (const path of key ? paths : []) writeFileSync(join(feeds, name, `${basename(path)}.update.sig`), signWith(key.secret, statement(NEW, basename(path), await sum(path, 'sha512', 'base64'))))
  await writeFeed(join(feeds, name), NEW, '## A trial\n\n- Nothing new')
}
/** Bytes change on the way, in every part: an updater fetches only the parts that are new. The feed still tells of the right file. */
async function damaged(paths) {
  await offer('bad-damaged-on-the-way', paths)
  const file = join(feeds, 'bad-damaged-on-the-way', basename(paths[0]))
  const bytes = readFileSync(file)
  for (let at = 2_000; at < bytes.length; at += 4_096) bytes[at] ^= 1
  writeFileSync(file, bytes)
}

/** A Mac asks for Apple's signature, the other two for the one with our own key (src/main/signature.ts). */
async function unsigned(paths) {
  await offer('bad-without-our-key', paths, null)
  await offer('bad-with-the-key-of-another', paths, another)
}

rmSync('trial', { recursive: true, force: true })
if (platform === 'darwin') {
  pack(OLD, '--mac', 'dir', '--arm64')
  mkdirSync('trial/older', { recursive: true })
  run('ditto', 'dist/mac-arm64/Nexus (Electron).app', 'trial/older/Nexus (Electron).app')
  pack(NEW, '--mac', 'zip', '--arm64')
  const [zip] = files(/\.zip$/)
  await offer('good', [zip])
  await damaged([zip])
  const app = 'dist/mac-arm64/Nexus (Electron).app'
  for (const [name, who] of [['bad-signed-by-somebody-else', 'Somebody else'], ['bad-not-signed', '-']]) {
    const folder = join('trial', name)
    run('ditto', app, join(folder, basename(app)))
    run('codesign', '--force', '--deep', '--preserve-metadata=entitlements', '--sign', who, join(folder, basename(app)))
    const made = join(folder, basename(zip))
    run('ditto', '-c', '-k', '--sequesterRsrc', '--keepParent', join(folder, basename(app)), made)
    await offer(name, [made])
    rmSync(folder, { recursive: true })
  }
} else if (platform === 'win32') {
  pack(OLD, '--win', 'nsis', '--x64')
  into('trial/older', files(/\.exe$/))
  pack(NEW, '--win', 'nsis', '--x64')
  const [exe] = files(/\.exe$/)
  await offer('good', [exe])
  await damaged([exe])
  await unsigned([exe])
  for (const [name, words] of [
    ['bad-not-signed', ['remove', '/s']],
    ['bad-signed-by-somebody-else', ['sign', '/fd', 'sha256', '/f', process.env.OTHER_PFX, '/p', process.env.WIN_CSC_KEY_PASSWORD]],
    // Our name in it, from nobody that Windows knows.
    ['bad-signed-with-a-copied-name', ['sign', '/fd', 'sha256', '/f', process.env.COPIED_PFX, '/p', process.env.WIN_CSC_KEY_PASSWORD]],
  ]) {
    const made = join('trial', name, basename(exe))
    into(join('trial', name), [exe])
    run(process.env.SIGNTOOL, ...words, made)
    await offer(name, [made])
    rmSync(join('trial', name), { recursive: true })
  }
} else {
  pack(OLD, '--linux', 'AppImage', 'deb', '--x64')
  into('trial/older', files(/\.(AppImage|deb)$/))
  pack(NEW, '--linux', 'AppImage', 'deb', '--x64')
  await offer('good', files(/\.(AppImage|deb)$/))
  await damaged(files(/\.AppImage$/))
  await unsigned(files(/\.AppImage$/))
}
console.log(readdirSync(feeds).join('\n'))
