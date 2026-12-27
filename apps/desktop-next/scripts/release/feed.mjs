// Writes what the updater reads, from the files of one version: latest-mac.yml, latest.yml (Windows) and
// latest-linux.yml, and SHA256SUMS. electron-builder would write them for each system apart, before the last signature.
//
//   node scripts/release/feed.mjs <folder with the files> <version> [notes.md]
//
// The feed is `<channel>/latest*.yml`, and names its files in `<channel>/<version>/`.
import { createHash } from 'node:crypto'
import { createReadStream, openSync, readdirSync, readFileSync, readSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { parts } from './versions.mjs'

export const FEEDS = { 'latest-mac.yml': /\.zip$/, 'latest.yml': /\.exe$/, 'latest-linux.yml': /\.(AppImage|deb)$/ }
/** The first file is the one for an updater that knows only one. */
const first = (name) => (/\.(AppImage|exe)$/.test(name) || /x64\.zip$/.test(name) ? 0 : 1)

async function sum(path, kind, as) {
  const hash = createHash(kind)
  for await (const part of createReadStream(path)) hash.update(part)
  return hash.digest(as)
}
/** An AppImage has the list of its blocks at its end, so that an update fetches only what changed. */
function blocksOf(path) {
  const { size } = statSync(path)
  const end = Buffer.alloc(4)
  readSync(openSync(path, 'r'), end, 0, 4, size - 4)
  const blocks = end.readUInt32BE()
  return blocks > 0 && blocks < size / 20 ? blocks : undefined
}

export async function writeFeed(folder, version, notes = '', date = new Date()) {
  parts(version)
  const files = readdirSync(folder).filter((name) => !(name in FEEDS) && name !== 'SHA256SUMS').sort()
  const wrong = files.filter((name) => !name.startsWith(`nexus-electron-${version}-`))
  if (wrong.length) throw new Error(`Not of ${version}: ${wrong.join(', ')}`)
  const written = []
  for (const [feed, shape] of Object.entries(FEEDS)) {
    const mine = files.filter((name) => shape.test(name)).sort((a, b) => first(a) - first(b))
    if (!mine.length) continue
    const rows = await Promise.all(mine.map(async (name) => {
      const path = join(folder, name)
      return { url: `${version}/${name}`, sha512: await sum(path, 'sha512', 'base64'), size: statSync(path).size, ...(name.endsWith('.AppImage') && { blockMapSize: blocksOf(path) }) }
    }))
    // Text in JSON's quotes is YAML too.
    const lines = [
      `version: ${version}`,
      'files:',
      ...rows.flatMap(({ url, sha512, size, blockMapSize }) => [`  - url: ${url}`, `    sha512: ${sha512}`, `    size: ${size}`, ...(blockMapSize ? [`    blockMapSize: ${blockMapSize}`] : [])]),
      `path: ${rows[0].url}`,
      `sha512: ${rows[0].sha512}`,
      `releaseDate: ${JSON.stringify(date.toISOString())}`,
      ...(notes.trim() ? [`releaseNotes: ${JSON.stringify(notes.trim())}`] : []),
    ]
    writeFileSync(join(folder, feed), `${lines.join('\n')}\n`)
    written.push(feed)
  }
  if (!written.length) throw new Error(`No file for any system in ${folder}`)
  const all = [...files, ...written]
  const sums = await Promise.all(all.map(async (name) => `${await sum(join(folder, name), 'sha256', 'hex')}  ${name}`))
  writeFileSync(join(folder, 'SHA256SUMS'), `${sums.join('\n')}\n`)
  return written
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [folder, version, notes] = process.argv.slice(2)
  console.log((await writeFeed(folder, version, notes && readFileSync(notes, 'utf8'))).join('\n'))
}
