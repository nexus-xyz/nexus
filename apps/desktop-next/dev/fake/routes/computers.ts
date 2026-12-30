import { part, Refused, type Routes } from '../routes'

const COMPUTERS = [
  { computerId: 'comp_1', name: "Sam's laptop", enabled: true },
  { computerId: 'comp_2', name: 'Build box', enabled: true },
  { computerId: 'comp_3', name: 'Old desktop', enabled: false },
]
const saved = () => ({ computerId: null as string | null })

export default {
  'GET /v1/computers': () => ({ computers: COMPUTERS }),
  // What was started for this computer from elsewhere: the engine asks on its own.
  'GET /v1/computers/:id/sessions': () => ({ sessions: [] }),
  'GET /v1/computers/default': ({ world }) => part(world, 'defaultComputer', saved),
  'PUT /v1/computers/default': ({ world, body }) => {
    const { computerId } = body as { computerId?: string | null }
    if (computerId === undefined || (computerId !== null && !COMPUTERS.some((c) => c.computerId === computerId && c.enabled))) throw new Refused(400, 'invalid_request', 'Pick a computer that runs local subsessions.')
    part(world, 'defaultComputer', saved).computerId = computerId
    return { computerId }
  },
} satisfies Routes
