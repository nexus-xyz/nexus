// What a release signs about each file, so that an app on Windows or Linux takes only our updates. src/main/signature.ts
// checks it, and reads the same lines. Without anything from npm: the job that holds the key runs it.
//
//   node statement.mjs <version> <file>...   writes <file>.statement beside each
//
// `minisign -S -l` signs that, and `<file>.update.sig` gets the base64 of the signature file. feed.mjs puts it into the feed.
import { createHash, createPrivateKey, generateKeyPairSync, randomBytes, sign } from 'node:crypto'
import { createReadStream, writeFileSync } from 'node:fs'
import { basename } from 'node:path'
import { pathToFileURL } from 'node:url'
import { words } from './systems.mjs'

export const statement = (version, file, sha512) => `nexus-desktop-update\n${version}\n${file}\n${sha512}\n`
export async function sum(path, kind, as) {
  const hash = createHash(kind)
  for await (const part of createReadStream(path)) hash.update(part)
  return hash.digest(as)
}

/** A made-up key, for tests: minisign's public key file, in base64, and what signs a text as `minisign -S -l` does. */
export function madeUpKey() {
  const { publicKey, privateKey } = generateKeyPairSync('ed25519')
  const id = randomBytes(8)
  const raw = publicKey.export({ format: 'der', type: 'spki' }).subarray(-32)
  const b64 = (...parts) => Buffer.concat(parts).toString('base64')
  return {
    public: Buffer.from(`untrusted comment: made up\n${b64(Buffer.from('Ed'), id, raw)}\n`).toString('base64'),
    secret: b64(id, privateKey.export({ format: 'der', type: 'pkcs8' })),
  }
}
export const signWith = (secret, text, comment = 'made up') => signature(secret, 'Ed', Buffer.from(text), comment)
/** As `minisign -S` signs a file for today's app: of its hash, with the words of a release. */
export const signFile = async (secret, path, version, said = words(basename(path), version)) => signature(secret, 'ED', await sum(path, 'blake2b512'), said)
function signature(secret, kind, content, comment) {
  const bytes = Buffer.from(secret, 'base64')
  const key = createPrivateKey({ key: bytes.subarray(8), format: 'der', type: 'pkcs8' })
  const mine = sign(null, content, key)
  const whole = sign(null, Buffer.concat([mine, Buffer.from(comment)]), key)
  return Buffer.from(`untrusted comment: made up\n${Buffer.concat([Buffer.from(kind), bytes.subarray(0, 8), mine]).toString('base64')}\ntrusted comment: ${comment}\n${whole.toString('base64')}\n`).toString('base64')
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const [version, ...files] = process.argv.slice(2)
  for (const file of files) writeFileSync(`${file}.statement`, statement(version, basename(file), await sum(file, 'sha512', 'base64')))
}
