// Seals a plan's token to the key of one cloud machine (RFC 9180: HPKE base mode, X25519, HKDF-SHA256, AES-256-GCM), so
// that the website and Gateway carry it without being able to read it. The machine's host opens it: nexus-client's e2e.rs,
// `PlanLoginKey`. Its test opens a text that planSeal.test.ts made here.

const LABEL = 'nexus-plan-login-v1'
type Bytes = Uint8Array<ArrayBuffer>
const text = (value: string): Bytes => new TextEncoder().encode(value)
const join = (...parts: Bytes[]): Bytes => {
  const all = new Uint8Array(parts.reduce((sum, { length }) => sum + length, 0))
  let at = 0
  for (const part of parts) {
    all.set(part, at)
    at += part.length
  }
  return all
}
/** Two bytes, the high one first. */
const two = (value: number) => new Uint8Array([value >> 8, value & 255])
export const toBase64Url = (bytes: Bytes) => btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replace(/=+$/, '')
const fromBase64Url = (value: string): Bytes => Uint8Array.from(atob(value.replaceAll('-', '+').replaceAll('_', '/')), (char) => char.charCodeAt(0))

/** What the seal is bound to: the purpose and the machine. */
const infoOf = (machine: string) => join(...[text(LABEL), text(machine)].flatMap((field) => [two(field.length), field]))

const KEM = join(text('KEM'), two(0x0020))
const SUITE = join(text('HPKE'), two(0x0020), two(0x0001), two(0x0002))
const V1 = text('HPKE-v1')
const NONE = new Uint8Array(0)

async function mac(key: Bytes, data: Bytes): Promise<Bytes> {
  // No key is the same as one of zeros, and a browser refuses an empty one.
  const own = await crypto.subtle.importKey('raw', key.length ? key : new Uint8Array(32), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
  return new Uint8Array(await crypto.subtle.sign('HMAC', own, data))
}
const extract = (suite: Bytes, salt: Bytes, label: string, value: Bytes) => mac(salt, join(V1, suite, text(label), value))
/** At most one block, which is all that is asked for here. */
const expand = async (suite: Bytes, secret: Bytes, label: string, info: Bytes, length: number): Promise<Bytes> => (await mac(secret, join(two(length), V1, suite, text(label), info, new Uint8Array([1])))).slice(0, length)

/** `key`: the machine's, in base64url. Answers what only that machine opens, in base64url. Each seal has a key pair of its own. */
export async function sealFor(machine: string, key: string, secret: string): Promise<string> {
  const theirs = fromBase64Url(key)
  if (theirs.length !== 32) throw new Error('That is no key of a machine.')
  const pair = (await crypto.subtle.generateKey({ name: 'X25519' }, false, ['deriveBits'])) as CryptoKeyPair
  const ours = new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey))
  const shared = new Uint8Array(await crypto.subtle.deriveBits({ name: 'X25519', public: await crypto.subtle.importKey('raw', theirs, { name: 'X25519' }, false, []) }, pair.privateKey, 256))
  if (shared.every((byte) => byte === 0)) throw new Error('That is no key of a machine.')
  const agreed = await expand(KEM, await extract(KEM, NONE, 'eae_prk', shared), 'shared_secret', join(ours, theirs), 32)
  const context = join(new Uint8Array([0]), await extract(SUITE, NONE, 'psk_id_hash', NONE), await extract(SUITE, NONE, 'info_hash', infoOf(machine)))
  const own = await extract(SUITE, agreed, 'secret', NONE)
  const cipher = await crypto.subtle.importKey('raw', await expand(SUITE, own, 'key', context, 32), 'AES-GCM', false, ['encrypt'])
  const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv: await expand(SUITE, own, 'base_nonce', context, 12) }, cipher, text(secret))
  return toBase64Url(join(ours, new Uint8Array(sealed)))
}
