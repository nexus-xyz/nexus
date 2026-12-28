import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, it } from 'vitest'
import { devicePublic, newDeviceSecret } from './deviceKey'

// The device vector that the Rust client and every other Nexus client also pass.
const VECTORS = join(import.meta.dirname, '../../../../crates/nexus-client/tests/e2e-vectors.json')
const [device] = (JSON.parse(readFileSync(VECTORS, 'utf8')) as { devices: { secret: string; encryption_key_b64u: string; signing_key_b64u: string; short_code: string }[] }).devices

describe('the device key', () => {
  it('has the public keys and the code that every other Nexus client gives it', () => {
    expect(devicePublic(Buffer.from(device!.secret, 'hex').toString('base64url'))).toEqual({ encryptionKey: device!.encryption_key_b64u, signingKey: device!.signing_key_b64u, code: device!.short_code })
  })

  it('makes a new key that reads back', () => {
    const secret = newDeviceSecret()
    expect(devicePublic(secret)?.code).toMatch(/^[A-Z2-7]{16}$/)
    expect(newDeviceSecret()).not.toBe(secret)
  })

  it('takes no text that is not a key', () => {
    expect(devicePublic('')).toBeNull()
    expect(devicePublic('not a key')).toBeNull()
    expect(devicePublic(Buffer.alloc(32).toString('base64url'))).toBeNull()
  })
})
