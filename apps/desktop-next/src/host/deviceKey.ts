import { createHash, createPrivateKey, createPublicKey, randomBytes } from 'node:crypto'

// This computer's device key for encrypted session sync and Remote control: the X25519 private key, then the Ed25519
// seed, 64 bytes as base64url text (nexus-client's `DeviceKey::secret_bytes`). The desktop app keeps the same text in its
// keychain (crates/nexus-desktop-core/src/device_key.rs). Only the host holds it: the page gets the public keys' code.

const KEY_LEN = 32
const SECRET_LEN = 2 * KEY_LEN
const FINGERPRINT_LABEL = 'nexus-holder-fingerprint-v1'
const BASE32 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'
// PKCS #8 wrappers of a raw 32-byte private key (RFC 8410): X25519 is OID 1.3.101.110, Ed25519 1.3.101.112.
const X25519_PKCS8 = Buffer.from('302e020100300506032b656e04220420', 'hex')
const ED25519_PKCS8 = Buffer.from('302e020100300506032b657004220420', 'hex')

/** What Gateway and the page may know of a device key. */
export interface DevicePublic {
  /** base64url, as Gateway lists them. */
  encryptionKey: string
  signingKey: string
  /** The 16 characters a person compares when they approve this computer on another device. */
  code: string
}

/** A new key, as text. */
export const newDeviceSecret = (): string => randomBytes(SECRET_LEN).toString('base64url')

function publicOf(prefix: Buffer, raw: Buffer): Buffer {
  const jwk = createPublicKey(createPrivateKey({ key: Buffer.concat([prefix, raw]), format: 'der', type: 'pkcs8' })).export({ format: 'jwk' })
  return Buffer.from(jwk.x ?? '', 'base64url')
}

/** Each field as its length in 2 big-endian bytes, then its bytes. */
const lengthPrefixed = (fields: Buffer[]) => Buffer.concat(fields.flatMap((field) => [Buffer.of(field.length >>> 8, field.length & 0xff), field]))

/** The fingerprint's first 10 bytes as 16 base32 characters (nexus-client's `short_code`). */
export function shortCode(fingerprint: Buffer): string {
  let code = ''
  let bits = 0
  let value = 0
  for (const byte of fingerprint.subarray(0, 10)) {
    value = (value << 8) | byte
    bits += 8
    while (bits >= 5) {
      bits -= 5
      code += BASE32[(value >>> bits) & 31]
    }
    value &= (1 << bits) - 1
  }
  return code
}

/** The public half of a stored key. Null: the text is not a device key. */
export function devicePublic(secret: string): DevicePublic | null {
  const bytes = Buffer.from(secret.trim(), 'base64url')
  if (bytes.length !== SECRET_LEN || bytes.toString('base64url') !== secret.trim()) return null
  const encryption = publicOf(X25519_PKCS8, bytes.subarray(0, KEY_LEN))
  const signing = publicOf(ED25519_PKCS8, bytes.subarray(KEY_LEN))
  const fingerprint = createHash('sha256')
    .update(lengthPrefixed([Buffer.from(FINGERPRINT_LABEL), encryption, signing]))
    .digest()
  return { encryptionKey: encryption.toString('base64url'), signingKey: signing.toString('base64url'), code: shortCode(fingerprint) }
}
