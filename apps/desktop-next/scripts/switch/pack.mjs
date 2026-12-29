// For scripts/switch.mjs: packs the app that takes the place of today's (GPUI) twice, as release and next one, the way a
// release does, and signs both with a made-up key.
//
//   node scripts/switch/pack.mjs <arm64 or x64> [beta] [stable]
//
// After it: switched/site is what the downloads server would have, and switched/key.json has the made-up key.
import { execFileSync } from 'node:child_process'
import { copyFileSync, existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { basename, join, resolve } from 'node:path'
import { writeFeed } from '../release/feed.mjs'
import { madeUpKey, signFile, signWith, statement, sum } from '../release/statement.mjs'
import { writeNext } from '../release/today.mjs'
import { CHANNELS, FEED } from './older.mjs'

const { platform, env } = process
const [arch = process.arch, ...asked] = process.argv.slice(2)
const run = (program, ...words) => execFileSync(program, words, { stdio: 'inherit' })
const key = madeUpKey()

async function pack(place, version) {
  rmSync('dist', { recursive: true, force: true })
  const targets = platform === 'darwin' ? ['--mac', 'dir', `--${arch}`] : platform === 'win32' ? ['--win', 'dir', '--x64'] : ['--linux', 'AppImage', '--x64']
  execFileSync(process.execPath, ['node_modules/electron-builder/cli.js', '--config', 'electron-builder.release.cjs', '--publish', 'never', ...targets], {
    stdio: 'inherit',
    env: { ...env, NEXUS_BUILD_VERSION: version, NEXUS_PLACE: 'installed', NEXUS_SIGNING: 'trial', NEXUS_DOWNLOADS: FEED, NEXUS_UPDATER_KEYS: key.public },
  })
  const to = join('switched', 'site', place, version)
  mkdirSync(to, { recursive: true })
  const name = `nexus-desktop-${version}`
  if (platform === 'darwin') {
    const folder = readdirSync('dist').find((one) => existsSync(join('dist', one, 'Nexus.app')))
    execFileSync('packaging/mac/pack.sh', [join('dist', folder, 'Nexus.app'), version, arch === 'arm64' ? 'arm64' : 'x86_64', to], { stdio: 'inherit', env: { ...env, SIGN_AS: env.CSC_NAME } })
    // As it was signed: scripts/switch.mjs reads which programs may see the sign-in.
    run('ditto', join('dist', folder, 'Nexus.app'), join('switched', 'apps', version, 'Nexus.app'))
  } else if (platform === 'win32') {
    const program = [env.MAKENSIS, 'C:\\Program Files (x86)\\NSIS\\makensis.exe'].find((path) => path && existsSync(path)) ?? 'makensis'
    run(program, '/V2', '/DPLAIN', `/DVERSION=${version}`, `/DSTAGE=${resolve('dist/win-unpacked')}`, `/DICON=${resolve('build/icon.ico')}`, `/DOUTFILE=${resolve(to, `${name}-windows-x86_64.exe`)}`, 'packaging\\windows\\installer.nsi')
  } else {
    const image = readdirSync('dist').find((one) => one.endsWith('.AppImage'))
    copyFileSync(join('dist', image), join(to, image))
    run('packaging/linux/pack.sh', join(to, image), version, to)
  }
  for (const file of readdirSync(to)) {
    const path = join(to, file)
    writeFileSync(`${path}.sig`, await signFile(key.secret, path, version))
    writeFileSync(`${path}.update.sig`, signWith(key.secret, statement(version, basename(file), await sum(path, 'sha512', 'base64'))))
  }
  writeNext(to, version, `${FEED}/${place}/${version}`)
  await writeFeed(to, version, '## A trial\n\n- Nothing new')
}

rmSync('switched', { recursive: true, force: true })
for (const { place, first, next } of (asked.length ? asked : ['beta']).map((channel) => CHANNELS[channel])) {
  await pack(place, first)
  await pack(place, next)
}
writeFileSync(join('switched', 'key.json'), JSON.stringify(key))
rmSync('dist', { recursive: true, force: true })
