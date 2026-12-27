import { createDecipheriv, createHmac, createPrivateKey, createPublicKey, diffieHellman } from 'node:crypto'
import { expect, it } from 'vitest'
import { sealFor } from './planSeal'

// The machine's side is Rust (nexus-client's e2e.rs). Here it is written once more, with node's own functions, so that a
// mistake in planSeal.ts is not made twice in the same way. VECTOR in that Rust test was made by `sealFor`.

const PRIVATE = Buffer.from('5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb', 'hex')
const theirs = createPrivateKey({ key: Buffer.concat([Buffer.from('302e020100300506032b656e04220420', 'hex'), PRIVATE]), format: 'der', type: 'pkcs8' })
const PUBLIC = createPublicKey(theirs).export({ format: 'jwk' }).x!

const mac = (key: Buffer, ...data: (Buffer | string)[]) => createHmac('sha256', key).update(Buffer.concat(data.map((one) => Buffer.from(one as never)))).digest()
function open(machine: string, sealed: string): string {
  const all = Buffer.from(sealed, 'base64url')
  const enc = all.subarray(0, 32)
  const dh = diffieHellman({ privateKey: theirs, publicKey: createPublicKey({ key: { kty: 'OKP', crv: 'X25519', x: enc.toString('base64url') }, format: 'jwk' }) })
  const [kem, suite, none] = [Buffer.from('KEM\x00\x20', 'latin1'), Buffer.from('HPKE\x00\x20\x00\x01\x00\x02', 'latin1'), Buffer.alloc(0)]
  const expand = (id: Buffer, prk: Buffer, label: string, info: Buffer, size: number) => mac(prk, Buffer.from([0, size]), 'HPKE-v1', id, label, info, Buffer.from([1])).subarray(0, size)
  const agreed = expand(kem, mac(none, 'HPKE-v1', kem, 'eae_prk', dh), 'shared_secret', Buffer.concat([enc, Buffer.from(PUBLIC, 'base64url')]), 32)
  const field = (text: string) => Buffer.concat([Buffer.from([0, text.length]), Buffer.from(text)])
  const context = Buffer.concat([Buffer.from([0]), mac(none, 'HPKE-v1', suite, 'psk_id_hash'), mac(none, 'HPKE-v1', suite, 'info_hash', field('nexus-plan-login-v1'), field(machine))])
  const secret = mac(agreed, 'HPKE-v1', suite, 'secret')
  const cipher = createDecipheriv('aes-256-gcm', expand(suite, secret, 'key', context, 32), expand(suite, secret, 'base_nonce', context, 12))
  cipher.setAuthTag(all.subarray(-16))
  return Buffer.concat([cipher.update(all.subarray(32, -16)), cipher.final()]).toString()
}

it('only the machine that it is for opens it', async () => {
  const sealed = await sealFor('cm_1', PUBLIC, 'a login')
  expect(sealed).toMatch(/^[\w-]+$/)
  expect(open('cm_1', sealed)).toBe('a login')
  expect(() => open('cm_2', sealed)).toThrow()
  expect(await sealFor('cm_1', PUBLIC, 'a login')).not.toBe(sealed)
  if (process.env.SHOW_VECTOR) console.log(PUBLIC, sealed)
})
it('takes no key that is none', async () => {
  for (const wrong of ['', 'AAAA', 'A'.repeat(43)]) await expect(sealFor('cm_1', wrong, 'a login')).rejects.toThrow()
})
