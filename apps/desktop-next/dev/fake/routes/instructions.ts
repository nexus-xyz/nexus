import { part, Refused, type Routes } from '../routes'

const make = () => ({ text: '- Keep changes small.\n- Run the tests before you say that something works.\n', version: 3 })
export default {
  'GET /v1/agent-instructions': ({ world }) => part(world, 'instructions', make),
  'PUT /v1/agent-instructions': ({ world, body }) => {
    const now = part(world, 'instructions', make)
    const { text } = body as { text?: unknown }
    if (typeof text !== 'string' || Buffer.byteLength(text) > 64 * 1024 || text.includes('\0')) throw new Refused(400, 'instructions_invalid', 'text must be a string of at most 65536 bytes without NUL characters')
    return Object.assign(now, { text, version: now.version + 1 })
  },
} satisfies Routes
