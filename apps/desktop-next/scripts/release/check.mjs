// Before anything is uploaded: are these exactly the files of this version, each as the signing job left it? The job
// that publishes holds no key, and takes nothing that this does not say yes to. Nothing here is from npm.
//
//   node scripts/release/check.mjs <folder> <version> <beside or installed> <file with our public keys>
import { createPublicKey, verify } from 'node:crypto'
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { statement, sum } from './statement.mjs'
import { SYSTEMS } from './systems.mjs'
import { parts } from './versions.mjs'

const ENDS = {
  beside: ['macos-arm64.dmg', 'macos-arm64.zip', 'macos-x86_64.dmg', 'macos-x86_64.zip', 'win-x64.exe', 'linux-x86_64.AppImage', 'linux-amd64.deb'],
  installed: ['macos-arm64.dmg', 'macos-arm64.zip', 'macos-x86_64.dmg', 'macos-x86_64.zip', 'windows-x86_64.exe', 'linux-x86_64.AppImage', 'linux-x86_64.tar.xz'],
}
/** The names that a version has, and no other: what a run says never becomes a path in the bucket. */
export const namesOf = (version, place) => ENDS[place].map((end) => `${place === 'installed' ? 'nexus-desktop' : 'nexus-electron'}-${version}-${end}`)

/** Today's app refuses a larger download, so its people would stay where they are (nexus-desktop-updates, http.rs). */
const LARGEST = 512 * 1024 * 1024

const DER = Buffer.from('302a300506032b6570032100', 'hex')
/** `content`: what the kind of signature is of, `Ed` the text itself and `ED` its hash. Returns the signed words, or stops. */
function signed(keys, kind, content, signature, what) {
  const [, first = '', comment = '', second = ''] = Buffer.from(signature, 'base64').toString('utf8').split('\n')
  const bytes = Buffer.from(first, 'base64')
  const words = comment.replace(/^trusted comment: /, '')
  const ok = bytes.length === 74 && bytes.toString('latin1', 0, 2) === kind && keys.some((line) => {
    const key = Buffer.from(Buffer.from(line, 'base64').toString().split('\n')[1] ?? '', 'base64')
    if (key.length !== 42 || !key.subarray(2, 10).equals(bytes.subarray(2, 10))) return false
    const made = createPublicKey({ key: Buffer.concat([DER, key.subarray(10)]), format: 'der', type: 'spki' })
    return verify(null, content, made, bytes.subarray(10)) && verify(null, Buffer.concat([bytes.subarray(10), Buffer.from(words)]), made, Buffer.from(second, 'base64'))
  })
  if (!ok) throw new Error(`${what} is not signed with our key.`)
  return words
}

export async function check(folder, version, place, keys) {
  parts(version)
  if (!ENDS[place]) throw new Error(`${place} is beside or installed.`)
  const files = namesOf(version, place)
  const feeds = ['latest-linux.yml', 'latest-mac.yml', 'latest.yml']
  const wanted = [...files, ...feeds, 'SHA256SUMS', ...(place === 'installed' ? ['next.json', ...files.map((name) => `${name}.sig`)] : [])].sort()
  const there = readdirSync(folder).sort()
  const odd = [...there.filter((name) => !wanted.includes(name)).map((name) => `${name} is too many`), ...wanted.filter((name) => !there.includes(name)).map((name) => `${name} is missing`)]
  if (odd.length) throw new Error(`These are not the files of ${version}: ${odd.join(', ')}.`)
  for (const name of files) if (place === 'installed' && statSync(join(folder, name)).size > LARGEST) throw new Error(`${name} is larger than today's app takes.`)
  const read = (name) => readFileSync(join(folder, name), 'utf8')

  const sums = new Map(read('SHA256SUMS').trim().split('\n').map((line) => line.split('  ').reverse()))
  for (const name of [...files, ...feeds]) if (sums.get(name) !== (await sum(join(folder, name), 'sha256', 'hex'))) throw new Error(`${name} is not what SHA256SUMS says.`)
  if (sums.size !== files.length + feeds.length) throw new Error('SHA256SUMS names something else too.')

  // What the feeds say of each file is what is there, and ours.
  const rows = new Map()
  for (const feed of feeds) {
    if (!read(feed).startsWith(`version: ${version}\n`)) throw new Error(`${feed} is not of ${version}.`)
    for (const [, url, sha512, rest] of read(feed).matchAll(/^ {2}- url: (\S+)\n {4}sha512: (\S+)\n((?: {4}\S.*\n)*)/gm)) rows.set(url, { sha512, signature: /signature: (\S+)/.exec(rest)?.[1] ?? '' })
  }
  const taken = files.filter((name) => !/\.(dmg|tar\.xz)$/.test(name))
  if (rows.size !== taken.length) throw new Error('The feeds name something else too.')
  for (const name of taken) {
    const row = rows.get(`../${version}/${name}`)
    if (row?.sha512 !== (await sum(join(folder, name), 'sha512', 'base64'))) throw new Error(`The feed tells of another ${name}.`)
    signed(keys, 'Ed', Buffer.from(statement(version, name, row.sha512)), row.signature, `${name} in the feed`)
  }
  if (place !== 'installed') return files

  const next = JSON.parse(read('next.json'))
  const own = Object.values(SYSTEMS)
  for (const name of files) {
    const [key] = own.find(([, end]) => name === `nexus-desktop-${version}-${end}`) ?? []
    const said = signed(keys, 'ED', await sum(join(folder, name), 'blake2b512'), read(`${name}.sig`).trim(), name).split('\t')
    const places = said.filter((word) => word.startsWith('next:')).join()
    if (!said.includes(`file:${name}`) || !said.includes(`version:${version}`) || places !== (key ? `next:${key}` : '')) throw new Error(`The signature of ${name} is of something else.`)
  }
  if (Object.keys(next).length !== own.length) throw new Error('next.json names something else too.')
  for (const [key, end, minimum] of own) {
    const [name, entry] = [`nexus-desktop-${version}-${end}`, next[key]]
    if (entry?.version !== version || entry.minimumSystem !== minimum || entry.signature !== read(`${name}.sig`).trim() || !entry.url.endsWith(`/${version}/${name}`) || entry.sha256 !== sums.get(name)) throw new Error(`next.json tells of another ${name}.`)
  }
  return files
}

export const keysIn = (path) => (existsSync(path) ? readFileSync(path, 'utf8') : '').split('\n').map((line) => line.trim()).filter((line) => line && !line.startsWith('#'))

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [folder, version, place, keys] = process.argv.slice(2)
  try {
    console.log((await check(folder, version, place, keysIn(keys))).join('\n'))
  } catch (error) {
    console.log(`::error::${error.message} Nothing was uploaded.`)
    process.exitCode = 1
  }
}
