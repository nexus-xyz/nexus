import { part, type Routes } from '../routes'

const make = () => [
  { id: 'tok_ci', kind: 'api', prefix: 'nx_4f2a', label: 'CI deploy bot', createdAt: '2026-11-02T10:00:00Z', expiresAt: null as string | null, current: false },
  { id: 'tok_cli', kind: 'cli', prefix: 'nx_91bc', label: 'laptop', createdAt: '2026-12-01T10:00:00Z', expiresAt: null, current: false },
  { id: 'tok_me', kind: 'cli', prefix: 'nx_77aa', label: 'This app', createdAt: '2026-12-20T10:00:00Z', expiresAt: null, current: true },
]

export default {
  'GET /v1/auth/tokens': ({ world }) => ({ tokens: part(world, 'tokens', make) }),
  'POST /v1/auth/tokens': ({ world, body }) => {
    const all = part(world, 'tokens', make)
    const made = { id: `tok_${all.length + 1}`, kind: 'api', prefix: 'nx_new1', label: (body as { label: string }).label, createdAt: new Date().toISOString(), expiresAt: null, current: false }
    all.unshift(made)
    return { ...made, token: ['nx', 'new1', 'fake', 'secret', 'shown', 'once'].join('_') }
  },
  'DELETE /v1/auth/tokens/:id': ({ world, params }) => {
    const all = part(world, 'tokens', make)
    all.splice(all.findIndex((one) => one.id === params.id), 1)
  },
} satisfies Routes
