// Writes what the updater reads, from the files of one version: latest-mac.yml, latest.yml (Windows) and
// latest-linux.yml, and SHA256SUMS. electron-builder would write them for each system apart, before the last signature.
//
//   node scripts/release/feed.mjs <folder with the files> <version> [notes.md]
//
// A version's files are in `<channel>/<version>/`, and the feed `latest*.yml` is in a folder beside that one.
// `<file>.update.sig`, when it is there, is our signature of what statement.mjs says about the file. Without it no app
// on Windows or Linux takes the file. It goes into the feed and is no file of its own.
// Nothing here is from npm: the job that signs runs it too.
import { existsSync, openSync, readdirSync, readFileSync, readSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { sum } from './statement.mjs'
import { parts } from './versions.mjs'

export const FEEDS = { 'latest-mac.yml': /\.zip$/, 'latest.yml': /\.exe$/, 'latest-linux.yml': /\.(AppImage|deb)$/ }
/** The app beside today's, and the one that takes its place, whose files have the names of today's. */
const NAMES = ['nexus-electron', 'nexus-desktop']
/** The first file is the one for an updater that knows only one. */
const first = (name) => (/\.(AppImage|exe)$/.test(name) || /(x64|x86_64)\.zip$/.test(name) ? 0 : 1)

/** An AppImage has the list of its blocks at its end, so that an update fetches only what changed. */
function blocksOf(path) {
  const { size } = statSync(path)
  const end = Buffer.alloc(4)
  readSync(openSync(path, 'r'), end, 0, 4, size - 4)
  const blocks = end.readUInt32BE()
  return blocks > 0 && blocks < size / 20 ? blocks : undefined
}
const signatureOf = (path) => (existsSync(`${path}.update.sig`) ? readFileSync(`${path}.update.sig`, 'utf8').trim() : undefined)

export async function writeFeed(folder, version, notes = '', date = new Date()) {
  parts(version)
  const files = readdirSync(folder).filter((name) => !(name in FEEDS) && name !== 'SHA256SUMS' && name !== 'next.json').sort()
  const wrong = files.filter((name) => !NAMES.some((one) => name.startsWith(`${one}-${version}-`)))
  if (wrong.length) throw new Error(`Not of ${version}: ${wrong.join(', ')}`)
  const written = []
  for (const [feed, shape] of Object.entries(FEEDS)) {
    const mine = files.filter((name) => shape.test(name)).sort((a, b) => first(a) - first(b))
    if (!mine.length) continue
    const rows = await Promise.all(mine.map(async (name) => {
      const path = join(folder, name)
      return { url: `../${version}/${name}`, signature: signatureOf(path), sha512: await sum(path, 'sha512', 'base64'), size: statSync(path).size, ...(name.endsWith('.AppImage') && { blockMapSize: blocksOf(path) }) }
    }))
    // Text in JSON's quotes is YAML too.
    const lines = [
      `version: ${version}`,
      'files:',
      ...rows.flatMap(({ url, signature, sha512, size, blockMapSize }) => [`  - url: ${url}`, `    sha512: ${sha512}`, `    size: ${size}`, ...(blockMapSize ? [`    blockMapSize: ${blockMapSize}`] : []), ...(signature ? [`    signature: ${signature}`] : [])]),
      `path: ${rows[0].url}`,
      `sha512: ${rows[0].sha512}`,
      `releaseDate: ${JSON.stringify(date.toISOString())}`,
      ...(notes.trim() ? [`releaseNotes: ${JSON.stringify(notes.trim())}`] : []),
    ]
    writeFileSync(join(folder, feed), `${lines.join('\n')}\n`)
    written.push(feed)
  }
  if (!written.length) throw new Error(`No file for any system in ${folder}`)
  const all = [...files.filter((name) => !name.endsWith('.sig')), ...written]
  const sums = await Promise.all(all.map(async (name) => `${await sum(join(folder, name), 'sha256', 'hex')}  ${name}`))
  writeFileSync(join(folder, 'SHA256SUMS'), `${sums.join('\n')}\n`)
  return written
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [folder, version, notes] = process.argv.slice(2)
  console.log((await writeFeed(folder, version, notes && readFileSync(notes, 'utf8'))).join('\n'))
}
