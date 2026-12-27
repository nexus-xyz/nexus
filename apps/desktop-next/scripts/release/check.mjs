// Before anything is uploaded: are these exactly the files of this version, each as the signing job left it? The job
// that publishes holds no key, and takes nothing that this does not say yes to. Nothing here is from npm.
//
//   node scripts/release/check.mjs <folder> <version> <file with our public keys>
import { createPublicKey, verify } from 'node:crypto'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { statement, sum } from './statement.mjs'
import { parts } from './versions.mjs'

const ENDS = ['macos-arm64.dmg', 'macos-arm64.zip', 'macos-x86_64.dmg', 'macos-x86_64.zip', 'win-x64.exe', 'linux-x86_64.AppImage', 'linux-amd64.deb']
/** The names that a version has, and no other: what a run says never becomes a path in the bucket. */
export const namesOf = (version) => ENDS.map((end) => `nexus-electron-${version}-${end}`)

const DER = Buffer.from('302a300506032b6570032100', 'hex')
/** Stops, unless `signature` is one of ours, of this text (`minisign -S -l`). */
function signed(keys, content, signature, what) {
  const [, first = '', comment = '', second = ''] = Buffer.from(signature, 'base64').toString('utf8').split('\n')
  const bytes = Buffer.from(first, 'base64')
  const words = comment.replace(/^trusted comment: /, '')
  const ok = bytes.length === 74 && bytes.toString('latin1', 0, 2) === 'Ed' && keys.some((line) => {
    const key = Buffer.from(Buffer.from(line, 'base64').toString().split('\n')[1] ?? '', 'base64')
    if (key.length !== 42 || !key.subarray(2, 10).equals(bytes.subarray(2, 10))) return false
    const made = createPublicKey({ key: Buffer.concat([DER, key.subarray(10)]), format: 'der', type: 'spki' })
    return verify(null, content, made, bytes.subarray(10)) && verify(null, Buffer.concat([bytes.subarray(10), Buffer.from(words)]), made, Buffer.from(second, 'base64'))
  })
  if (!ok) throw new Error(`${what} is not signed with our key.`)
}

export async function check(folder, version, keys) {
  parts(version)
  const files = namesOf(version)
  const feeds = ['latest-linux.yml', 'latest-mac.yml', 'latest.yml']
  const wanted = [...files, ...feeds, 'SHA256SUMS'].sort()
  const there = readdirSync(folder).sort()
  const odd = [...there.filter((name) => !wanted.includes(name)).map((name) => `${name} is too many`), ...wanted.filter((name) => !there.includes(name)).map((name) => `${name} is missing`)]
  if (odd.length) throw new Error(`These are not the files of ${version}: ${odd.join(', ')}.`)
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
  const taken = files.filter((name) => !name.endsWith('.dmg'))
  if (rows.size !== taken.length) throw new Error('The feeds name something else too.')
  for (const name of taken) {
    const row = rows.get(`../${version}/${name}`)
    if (row?.sha512 !== (await sum(join(folder, name), 'sha512', 'base64'))) throw new Error(`The feed tells of another ${name}.`)
    signed(keys, Buffer.from(statement(version, name, row.sha512)), row.signature, `${name} in the feed`)
  }
  return files
}

export const keysIn = (path) => (existsSync(path) ? readFileSync(path, 'utf8') : '').split('\n').map((line) => line.trim()).filter((line) => line && !line.startsWith('#'))

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [folder, version, keys] = process.argv.slice(2)
  try {
    console.log((await check(folder, version, keysIn(keys))).join('\n'))
  } catch (error) {
    console.log(`::error::${error.message} Nothing was uploaded.`)
    process.exitCode = 1
  }
}
