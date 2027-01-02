import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useSignedIn, useStanding } from './account'

// What the signed-in person may do in their organization (GET /v1/tenants/me). Pages hide or lock by it; Gateway still
// decides, and its refusal is shown.

export interface Access {
  signedIn: boolean
  /** False until the answer is here. */
  known: boolean
  /** A personal organization: just this person. */
  personal: boolean
  /** The least of them until Gateway says it. To show it, use `roleName`. */
  role: 'owner' | 'admin' | 'member'
  /** The role to show: nothing until Gateway said it. */
  roleName?: 'Owner' | 'Admin' | 'Member'
  org: string
  orgName: string
  orgSlug: string
  userId: string
  features: { bots?: boolean; botChatgpt?: boolean; botSetup?: boolean; agentSessionAudit?: boolean; apps?: boolean; actionRelay?: boolean; localBotConversation?: boolean }
  teams: { id: string; name: string; slug: string; parentId: string; lead: boolean }[]
  can(permission: string): boolean
}

const ROLES = { owner: 'Owner', admin: 'Admin', member: 'Member' } as const

export function useAccess(): Access {
  const account = useSignedIn()
  // Before the sign-in is read there is no account yet, which is not the same as nobody.
  const checking = useStanding() === 'checking'
  const me = useQuery({ queryKey: ['me'], queryFn: () => call('me.get'), enabled: !!account })
  const data = account ? me.data : undefined
  return {
    signedIn: !!account,
    known: !checking && (!account || !!data || me.isError),
    personal: data?.personal ?? false,
    role: data?.role ?? 'member',
    roleName: data && ROLES[data.role],
    org: account?.org ?? '',
    orgName: data?.orgName ?? account?.orgName ?? '',
    orgSlug: data?.orgSlug ?? account?.org ?? '',
    userId: data?.userId ?? '',
    features: data?.features ?? {},
    teams: data?.teams ?? [],
    can: (permission) => data?.permissions.includes(permission) ?? false,
  }
}
