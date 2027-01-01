import { defineRest } from './api'
import { list, obj, str, strings } from './read'

export interface Me {
  role: 'owner' | 'admin' | 'member'
  permissions: string[]
  personal: boolean
  orgName: string
  orgSlug: string
  userId: string
  userName: string
  email: string
  /** `botSetup`: a bot proposes its own setup in its chat, and the person accepts it there. `actionRelay`: bots and cloud
   *  sessions may change the app for the person, within what Settings grants them. */
  features: { bots?: boolean; botChatgpt?: boolean; botSetup?: boolean; agentSessionAudit?: boolean; apps?: boolean; actionRelay?: boolean; localBotConversation?: boolean }
  /** The teams the person is in, and whether they lead it. */
  teams: { id: string; name: string; slug: string; parentId: string; lead: boolean }[]
}

declare module './api' {
  interface RestApi {
    'me.get': { params: void; result: Me }
  }
}

export default defineRest<'me'>({
  'me.get': async (_params, rest) => {
    const me = obj(await rest.shared('/v1/tenants/me'))
    const tenant = obj(me.tenant ?? me.org)
    const user = obj(me.user ?? me.person)
    const role = str(me.role)
    return {
      role: role === 'owner' || role === 'admin' ? role : 'member',
      permissions: strings(me.permissions),
      personal: me.personal === true || tenant.personal === true || tenant.kind === 'personal',
      orgName: str(tenant.name),
      orgSlug: str(tenant.slug) || str(tenant.id),
      userId: str(user.id) || str(me.userId),
      userName: str(user.name) || str(user.displayName),
      email: str(user.email),
      features: { bots: obj(me.features).bots === true, botChatgpt: obj(me.features).botChatgpt === true, botSetup: obj(me.features).botSetup === true, agentSessionAudit: obj(me.features).agentSessionAudit === true, apps: obj(me.features).apps === true, actionRelay: obj(me.features).actionRelay === true, localBotConversation: obj(me.features).localBotConversation === true },
      teams: list(me.teams).map((t) => ({ id: str(t.id), name: str(t.name), slug: str(t.slug), parentId: str(t.parentId), lead: t.role === 'lead' })),
    }
  },
})
