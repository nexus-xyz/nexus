// Puts a version where the apps look for it, or moves the feed back to an older one.
//
//   node scripts/release/bucket.mjs publish <channel's folder> <feed's folder in it> <version> <folder with the files>
//   node scripts/release/bucket.mjs back    <channel's folder> <feed's folder in it> <version>
//
// A channel's folder is desktop-oss/beta in the bucket. A version's files are written once and never again. SHA256SUMS
// comes last of them and says that all are there. Then each system's feed moves, over exactly the feed that was read, so
// nobody hears of a file that is not there and two runs never undo each other. Every call names one object: the account
// may not list. Nothing here touches `latest.json`, the feed of today's app, and nothing here is from npm.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { FEEDS } from './feed.mjs'
import { newer, parts } from './versions.mjs'

const KEEP = 'public, max-age=31536000, immutable'
/** A feed is asked for anew each time, also when it was moved back. The downloads server says the same. */
const SHORT = 'private, no-store, max-age=0'
const SYSTEMS = { 'latest-mac.yml': 'Mac', 'latest.yml': 'Windows', 'latest-linux.yml': 'Linux' }
const typeOf = (name) => (name.endsWith('.yml') ? 'application/yaml' : name === 'SHA256SUMS' ? 'text/plain; charset=utf-8' : 'application/octet-stream')

const gcloud = (...words) => execFileSync('gcloud', ['storage', ...words], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 64 << 20 })
/** Which writing of an object is there now. '0': none, which is also how a new one is asked for. */
function generation(object) {
  try {
    return gcloud('objects', 'describe', object, '--format=value(generation)').trim()
  } catch (error) {
    if (/not found|matched no objects|404/i.test(String(error.stderr))) return '0'
    throw new Error(`Couldn't read ${object}: ${String(error.stderr).trim()}`, { cause: error })
  }
}
const textAt = (object, at) => gcloud('cat', `${object}#${at}`)
function write(from, object, over, name, cache) {
  try {
    gcloud('cp', `--if-generation-match=${over}`, `--cache-control=${cache}`, `--content-type=${typeOf(name)}`, from, object)
  } catch (error) {
    if (!/412|precondition|conditionNotMet/i.test(String(error.stderr))) throw error
    throw new Error(over === '0' ? `${object} is there already, from a run that broke. Release the next version.` : `${object} was moved by somebody else meanwhile. It stays as it is.`, { cause: error })
  }
}

const versionIn = (text, object) => {
  const [, version] = /^version: (\S+)$/m.exec(text) ?? []
  if (!version) throw new Error(`${object} names no version.`)
  parts(version)
  return version
}
/** The feed's folder has the shape of a version, and none of its own files (electron-builder.release.cjs). */
function isFeed(name) {
  if (name !== '0.0.0-beta.1') throw new Error(`${name} is no feed's folder.`)
}
function feedsAt(folder) {
  return Object.keys(FEEDS).map((name) => {
    const object = `${folder}/${name}`
    const at = generation(object)
    return { name, object, at, version: at === '0' ? undefined : versionIn(textAt(object, at), object) }
  })
}

export function publish(folder, feed, version, files, say = console.log) {
  isFeed(feed)
  parts(version)
  // The signatures for the feed are in the feed.
  const names = readdirSync(files).filter((name) => !/\.(update\.sig|statement)$/.test(name))
  const sums = readFileSync(join(files, 'SHA256SUMS'), 'utf8')
  const moves = feedsAt(`${folder}/${feed}`).filter(({ name }) => names.includes(name))
  if (!moves.length) throw new Error('There is no feed to move.')
  for (const { name } of moves) if (versionIn(readFileSync(join(files, name), 'utf8'), name) !== version) throw new Error(`${name} is not of ${version}.`)
  for (const { name, version: now } of moves) if (now && newer(now, version)) throw new Error(`The feed for ${SYSTEMS[name]} is at ${now}, which comes after ${version}. Nothing was uploaded.`)

  const done = `${folder}/${version}/SHA256SUMS`
  const at = generation(done)
  if (at === '0') {
    for (const name of [...names.filter((name) => name !== 'SHA256SUMS'), 'SHA256SUMS']) {
      write(join(files, name), `${folder}/${version}/${name}`, '0', name, KEEP)
      say(`uploaded ${version}/${name}`)
    }
  } else if (textAt(done, at) !== sums) throw new Error(`${version} is published already, with other files. A version never changes: release the next one.`)
  else say(`${version} is there already, the same. Only the feed is left.`)

  for (const { name, object, at, version: now } of moves) {
    if (now === version) {
      say(`${SYSTEMS[name]}: the feed is at ${version} already`)
      continue
    }
    write(join(files, name), object, at, name, SHORT)
    say(`${SYSTEMS[name]}: the feed moved from ${now ?? 'nothing'} to ${version}`)
  }
}

/** Apps that have the newer version keep it: none installs an older one. The others stop at `version`. */
export function back(folder, feed, version, say = console.log) {
  isFeed(feed)
  parts(version)
  if (generation(`${folder}/${version}/SHA256SUMS`) === '0') throw new Error(`${version} was never published whole. The feed did not move.`)
  const ahead = feedsAt(`${folder}/${feed}`).filter(({ version: now }) => now && newer(now, version))
  if (!ahead.length) throw new Error(`No feed is after ${version}. Nothing moved.`)
  const made = mkdtempSync(join(tmpdir(), 'nexus-feed-'))
  let stays = 0
  try {
    // All are read before one is written.
    const moves = ahead.map((feed) => {
      const from = `${folder}/${version}/${feed.name}`
      const at = generation(from)
      if (at === '0') return { ...feed, text: undefined }
      const text = textAt(from, at)
      if (versionIn(text, from) !== version) throw new Error(`${from} names another version. The feed did not move.`)
      return { ...feed, text }
    })
    for (const { name, object, at, version: now, text } of moves) {
      if (text === undefined) {
        stays++
        say(`::error::${SYSTEMS[name]}: ${version} has nothing for it, so its feed stays at ${now}.`)
        continue
      }
      writeFileSync(join(made, name), text)
      write(join(made, name), object, at, name, SHORT)
      say(`${SYSTEMS[name]}: the feed moved back from ${now} to ${version}`)
    }
  } finally {
    rmSync(made, { recursive: true, force: true })
  }
  return stays === 0
}

const [what, folder, ...words] = process.argv.slice(2)
if (process.argv[1]?.endsWith('bucket.mjs')) {
  try {
    if (what === 'publish') publish(folder, ...words)
    else if (what === 'back') process.exitCode = back(folder, ...words) ? 0 : 1
    else throw new Error('publish or back?')
  } catch (error) {
    console.log(`::error::${String(error.stderr ?? '').trim().replaceAll('\n', ' ') || error.message}`)
    process.exitCode = 1
  }
}
