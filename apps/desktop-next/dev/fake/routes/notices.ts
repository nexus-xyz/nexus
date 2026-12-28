import { part, Refused, type Routes } from '../routes'

// A world's `rest.notices` says what Nexus tells this build, and `rest.revoked` that it was withdrawn.

export default {
  'GET /v1/client-notices': ({ world }) => {
    const revoked = world.rest?.revoked as string | undefined
    if (revoked) throw new Refused(426, 'desktop_revoked', revoked)
    const gone = part(world, 'dismissedNotices', () => new Set<string>())
    const notices = (world.rest?.notices ?? []) as { id: string }[]
    return { enabled: true, pollAfterSeconds: 900, notices: notices.map((notice) => ({ ...notice, dismissed: gone.has(notice.id) })) }
  },
  'POST /v1/client-notices/:id/dismiss': ({ world, params }) => {
    part(world, 'dismissedNotices', () => new Set<string>()).add(params.id!)
    return {}
  },
} satisfies Routes
