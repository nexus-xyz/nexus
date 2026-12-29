// The feed of the app that is installed today (GPUI), so that its updater brings this one. That app reads
// `<channel>/latest.json`: its own newest version, and under `next` the app after it, for each system one file, our
// minisign signature of it and the oldest system it opens on. docs/RELEASE.md, "The switch".
//
//   node scripts/release/today.mjs <folder with the files> <version> <https address of that version's folder>
//
// It writes `next.json` into the folder: those entries, kept beside the files. No app hears of them before
// `bucket.mjs offer` puts them, or some of them, into `latest.json`.
// Nothing here is from npm.
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { SYSTEMS } from './systems.mjs'
import { newer, parts } from './versions.mjs'

/** The signature beside a file. Its signed words name the file, the version and the place it is for: that app compares all. */
function signatureOf(folder, file, version, key) {
  const path = join(folder, `${file}.sig`)
  if (!existsSync(path)) throw new Error(`${file} has no signature.`)
  const text = readFileSync(path, 'utf8').trim()
  const signed = /^trusted comment: (.*)$/m.exec(Buffer.from(text, 'base64').toString())?.[1]?.split('\t') ?? []
  if (![`file:${file}`, `version:${version}`, `next:${key}`].every((word) => signed.includes(word))) throw new Error(`The signature of ${file} is of something else: ${signed.join(' ')}`)
  return text
}

export function writeNext(folder, version, base) {
  parts(version)
  const place = version.includes('-beta.') ? 'desktop-oss/beta' : 'desktop/stable'
  if (!/^https?:\/\//.test(base) || !base.endsWith(`/${place}/${version}`)) throw new Error(`${base} is not the folder of ${version}.`)
  const made = {}
  for (const [key, end, minimumSystem] of Object.values(SYSTEMS)) {
    const file = `nexus-desktop-${version}-${end}`
    if (!existsSync(join(folder, file))) continue
    const bytes = readFileSync(join(folder, file))
    // The hash and the size are for whoever has no app yet: nexus.inc/download and the install scripts, as in `downloads`.
    made[key] = { version, url: `${base}/${file}`, signature: signatureOf(folder, file, version, key), minimumSystem, sha256: createHash('sha256').update(bytes).digest('hex'), size: bytes.length }
  }
  if (!Object.keys(made).length) throw new Error(`No file for today's app in ${folder}`)
  writeFileSync(join(folder, 'next.json'), `${JSON.stringify(made, null, 2)}\n`)
  return made
}

/**
 * What today's app reads after the switch: all that it reads now, and `next` for `systems` and for no other. Its own
 * version must be one that looks at the system before it takes `next`, which its release says with `readsNext`
 * (apps/desktop/packaging/feed.py). An earlier one never sees `next`: it gets that version first.
 */
export function offered(next, now, systems) {
  if (now?.readsNext !== true) throw new Error(`Today's app is at ${now?.version ?? 'nothing'}, which does not look at the system first. Release a version of it that does.`)
  const chosen = systems.map((system) => {
    if (!SYSTEMS[system]) throw new Error(`${system} is no system: ${Object.keys(SYSTEMS).join(', ')}`)
    const [key] = SYSTEMS[system]
    if (!now.platforms?.[key]) throw new Error(`${now.version} of today's app has nothing for ${system}, so nobody there would get it first.`)
    const entry = next[key]
    if (!entry?.minimumSystem) throw new Error(`There is nothing for ${system}.`)
    if (!newer(entry.version, now.version)) throw new Error(`Today's app is at ${now.version}, and ${entry.version} does not come after it.`)
    return [key, entry]
  })
  if (!chosen.length) throw new Error('For which systems?')
  return { ...withdrawn(now), next: Object.fromEntries(chosen) }
}

/** The same without `next`: whoever has not switched stays on today's app. */
export const withdrawn = (now) => Object.fromEntries(Object.entries(now).filter(([name]) => name !== 'next'))

/** Each download on a line of its own: the install script for Linux and Mac reads it without a parser of JSON. */
export function text({ downloads, ...head }) {
  const rows = Object.entries(downloads ?? {}).map(([kind, entry]) => `    ${JSON.stringify(kind)}: ${JSON.stringify(entry)}`)
  return `${JSON.stringify(head, null, 2).replace(/\n}$/, '')},\n  "downloads": {\n${rows.join(',\n')}\n  }\n}\n`
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) console.log(Object.keys(writeNext(...process.argv.slice(2))).join('\n'))
