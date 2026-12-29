import type { Routes } from '../routes'

export default {
  /** The person's phone. This computer waits for "Request approval", so no key is made. */
  'GET /v1/devices': () => ({ trust: 'approvals', devices: [{ id: 'dev_phone', name: 'iPhone', encryptionKey: 'e-phone', signingKey: 's-phone', state: 'trusted', createdAt: '2026-01-05T09:00:00.000Z' }] }),
} satisfies Routes
