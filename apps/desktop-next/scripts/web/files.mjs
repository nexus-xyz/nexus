import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { lstatSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

// Vercel addresses uploaded files by the SHA-1 of their bytes.
export const digest = bytes => createHash('sha1').update(bytes).digest('hex')
export const asset = /^assets\/[\w.-]+-[\w-]{8}\.(js|css|svg|ttf|woff2?)$/
const entries = ['boot.js', 'forget.js', 'THIRD_PARTY_NOTICES.txt']

export function check(names, legacy = false) {
  for (const name of entries) {
    if (!legacy || name !== entries[2]) assert(names.includes(name), `Missing ${name}`)
  }
  assert(names.some(name => asset.test(name)), 'Missing assets')
  for (const name of names) {
    assert(entries.includes(name) || name === 'build.txt' || asset.test(name), 'Unexpected site file')
  }
}

export function site(root, sha) {
  assert.match(sha, /^[a-f0-9]{40}$/)
  const files = new Map()
  for (const name of readdirSync(root, { recursive: true })) {
    const path = join(root, name)
    const stat = lstatSync(path)
    if (name === 'assets' && stat.isDirectory()) continue
    assert(stat.isFile() && stat.size && name !== 'build.txt', 'Unexpected site entry')
    const bytes = readFileSync(path)
    assert(!bytes.includes('sourceMappingURL='), 'Source map in site')
    files.set(name, bytes)
  }
  check([...files.keys()])
  files.set('build.txt', Buffer.from(sha))
  return files
}

if (import.meta.main) console.log(`Checked ${site('out/site', process.env.GITHUB_SHA).size - 1} site files`)
