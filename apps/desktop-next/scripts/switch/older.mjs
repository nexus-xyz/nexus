// The app that people have today, as it was released, but for two things that are inside its program: whose updates it
// takes, and where it looks for them. Both are replaced by a made-up key and by this computer, letter for letter, so that
// nothing else in it moves. It is only for scripts/switch.mjs and never leaves the computer.
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'

const KEY = /dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXkg?[A-Za-z0-9+/]+=*/g
const HOST = 'https://downloads.nexus.inc'
/** As long as the real one. */
export const FEED = 'http://127.0.0.1:47831/feed'

/** For each channel its folder on the downloads server, the feed of the app that takes the place (../electron-builder.release.cjs),
 *  and the versions that pack.mjs makes: the one that takes the place, and the one after it. */
export const CHANNELS = {
  beta: { place: 'desktop-oss/beta', feed: '0.0.0-beta.2', first: '0.16.0-beta.1', next: '0.16.0-beta.2' },
  stable: { place: 'desktop/stable', feed: '0.0.0', first: '0.16.0', next: '0.16.1' },
}

/** `key`: the public key file of minisign, in base64 (scripts/release/statement.mjs, madeUpKey). */
export function redirect(program, key) {
  const mine = Buffer.from(key, 'base64').toString().split('\n')[1]
  let text = readFileSync(program, 'latin1')
  const { length } = text
  const before = createHash('sha256').update(text, 'latin1').digest('hex')
  const count = { keys: 0, addresses: 0 }
  // Two files stand one after the other without anything between. Each is as long as its first line says.
  text = text.replace(KEY, (run) => {
    let made = ''
    for (let rest = run; rest;) {
      const [first, second] = Buffer.from(rest, 'base64').toString('latin1').split('\n')
      const long = Buffer.from(`${first}\n${'x'.repeat(56)}\n`).toString('base64').length
      if (!first.startsWith('untrusted comment: minisign public key') || !second || second.length < 56) return made + rest
      const file = Buffer.from(`${first}\n${mine}\n`).toString('base64')
      if (file.length !== long) throw new Error('A key of another length.')
      made += file
      rest = rest.slice(long)
      count.keys++
    }
    return made
  })
  text = text.replaceAll(HOST, () => {
    count.addresses++
    return FEED
  })
  if (text.length !== length || !count.keys || count.addresses < 2) throw new Error(`${program}: ${JSON.stringify(count)}`)
  writeFileSync(program, text, 'latin1')
  return { ...count, before }
}
