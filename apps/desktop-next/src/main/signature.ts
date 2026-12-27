import { createHash, createPublicKey, verify } from 'node:crypto'
import { createReadStream } from 'node:fs'
import { basename } from 'node:path'

// Is a download ours? Windows and Linux do not say so themselves (an app without a certificate has no name there), so
// a release signs a few lines about each file with the key that has always signed this app's updates, and nothing is
// installed before they fit: the same version, the same name, the same content. The key is minisign's, and its public
// half is in the app. Nobody who can only write to the feed or to the downloads can make them.
// scripts/release/statement.mjs writes the same lines.

/** What is signed. The first line keeps a signature from being used for anything else. */
export const statement = (version: string, file: string, sha512: string) => `nexus-desktop-update\n${version}\n${file}\n${sha512}\n`

interface Key {
  id: string
  key: ReturnType<typeof createPublicKey>
}
/** `Ed`, the key's number (8 bytes), the key (32 bytes). */
const DER = Buffer.from('302a300506032b6570032100', 'hex')
/** A line of updater-keys.txt: the public key file of minisign, in base64. */
export function keyOf(line: string): Key | null {
  const bytes = Buffer.from(Buffer.from(line, 'base64').toString('utf8').split('\n')[1]?.trim() ?? '', 'base64')
  if (bytes.length !== 42 || bytes.toString('latin1', 0, 2) !== 'Ed') return null
  return { id: bytes.toString('hex', 2, 10), key: createPublicKey({ key: Buffer.concat([DER, bytes.subarray(10)]), format: 'der', type: 'spki' }) }
}

/** Whether `signature` (a minisign signature file, in base64) is one of these keys' for exactly this text. */
export function signedBy(keys: readonly string[], text: string, signature: string): boolean {
  const [, first = '', comment = '', second = ''] = Buffer.from(signature, 'base64').toString('utf8').split(/\r?\n/)
  const bytes = Buffer.from(first, 'base64')
  const whole = Buffer.from(second, 'base64')
  // `Ed`: of the text itself. The other kind is of a hash that this program cannot make.
  if (bytes.length !== 74 || whole.length !== 64 || bytes.toString('latin1', 0, 2) !== 'Ed' || !comment.startsWith('trusted comment: ')) return false
  const id = bytes.toString('hex', 2, 10)
  const mine = bytes.subarray(10)
  const key = keys.map(keyOf).find((one) => one?.id === id)?.key
  return !!key && verify(null, Buffer.from(text), key, mine) && verify(null, Buffer.concat([mine, Buffer.from(comment.slice('trusted comment: '.length))]), key, whole)
}

async function sum(path: string) {
  const hash = createHash('sha512')
  for await (const part of createReadStream(path)) hash.update(part as Buffer)
  return hash.digest('base64')
}

/** Null when `path` is the file that we signed for `version`, else why not. `files` are the feed's. */
export async function notSigned(path: string, version: string, files: readonly unknown[], keys: readonly string[]): Promise<string | null> {
  try {
    const sha512 = await sum(path)
    const row = (files as { url?: unknown; sha512?: unknown; signature?: unknown }[]).find((one) => one.sha512 === sha512)
    if (typeof row?.url !== 'string') return 'its signature is of another file'
    if (typeof row.signature !== 'string') return 'it has no signature'
    return signedBy(keys, statement(version, basename(row.url), sha512), row.signature) ? null : 'its signature is not ours'
  } catch (error) {
    return `its signature could not be checked: ${(error as Error).message.split('\n')[0]}`
  }
}
