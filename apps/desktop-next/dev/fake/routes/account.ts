import { part, Refused, type Routes } from '../routes'

// As Gateway answers: `{ orgs }`, unordered, with the person's own space among them.
const ORGS = [
  { id: 'org_acme', slug: 'acme', name: 'Acme', kind: 'company', role: 'owner' },
  { id: 'org_beta', slug: 'beta-labs', name: 'Beta Labs', kind: 'company', role: 'member' },
  { id: 'org_sam', slug: 'sam', name: 'Sam Example', kind: 'personal', role: 'owner' },
]
type World = Parameters<Routes[string]>[0]['world']
/** A world may name its own. */
export const orgs = (world: World) => part(world, 'orgs', () => ORGS)
export const here = (world: World) => part(world, 'org', () => ({ id: orgs(world)[0]!.id }))

export default {
  'GET /v1/tenants/me': ({ world }) => {
    if (world.signedIn === false) throw new Refused(401, 'unauthorized', 'Sign in first.')
    // A world may have no organization at all.
    if (orgs(world).length === 0) return { user: { id: 'u_sam', name: 'Sam Example', email: 'sam@example.com' } }
    const org = orgs(world).find(({ id }) => id === here(world).id)!
    const member = org.role === 'member'
    return {
      tenant: org,
      user: { id: 'u_sam', name: 'Sam Example', email: 'sam@example.com' },
      role: org.role,
      permissions: member ? ['connections.manage_own'] : ['org.billing', 'org.settings', 'org.transfer', 'spend.read_all', 'referrals.read', 'provider_keys.manage', 'repositories.manage', 'policy.manage', 'members.manage', 'members.invite', 'teams.manage', 'chat_apps.manage', 'connections.manage_own', 'skills.promote', 'skills.approve_org', 'audit.export', 'artifacts.manage_all'],
      features: part(world, 'features', () => ({ bots: true })),
      teams: [{ id: 't_platform', slug: 'platform', name: 'Platform', role: 'lead' }, { id: 't_core', slug: 'core', name: 'Core', role: 'member', parentId: 't_platform' }],
      team: { slug: 'core' },
    }
  },
  'GET /v1/orgs': ({ world }) => ({ orgs: orgs(world).map((org) => ({ ...org, current: org.id === here(world).id })) }),
  'POST /v1/orgs/switch': ({ world, body }) => {
    const { org } = body as { org?: string }
    if (!orgs(world).some(({ id }) => id === org)) throw new Refused(404, 'not_found', 'No such organization.')
    here(world).id = org!
    return { token: `fake-${org}` }
  },
} satisfies Routes
