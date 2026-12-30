import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { bool, list, num, obj, seg, str, strings } from '../read'
import type { Target, PolicyView } from '../policy'

const pathOf = (target: Target) => ('team' in target ? `/v1/policies/teams/${seg(target.team)}` : target.agent === 'chat' ? '/v1/policies/organization' : `/v1/policies/agents/${target.agent}`)
const controlsOf = (team?: string) => (team ? `/v1/policies/teams/${seg(team)}/controls` : '/v1/policies/controls')

const rulesOf = (kind: 'bots' | 'meetings', team?: string) => `/v1/policies/${kind}${team ? `?team=${encodeURIComponent(team)}` : ''}`
/** A server without the rules says 404, one with the feature off 503. */
const absent = (error: unknown) => {
  if (error instanceof GatewayError && (error.status === 404 || error.status === 503)) return null
  throw error
}

const view = (answer: unknown): PolicyView => {
  const a = obj(answer)
  const rule = obj(a.rule)
  const effective = obj(a.effective)
  const texts = (map: unknown, read: (value: unknown) => string) => Object.fromEntries(Object.entries(obj(map)).flatMap(([key, value]) => (read(value) ? [[key, read(value)]] : [])))
  return {
    rule,
    allow: strings(rule.allow),
    deny: strings(rule.deny),
    defaults: texts(rule.defaults, str),
    custom: bool(a.custom),
    migrated: bool(a.migrated),
    allowed: strings(effective.allowed),
    effective: texts(effective.defaults, (entry) => str(obj(entry).model)),
    notes: strings(a.notes),
  }
}

/** Which rule decided: `organization · deny list · openai/*`. */
export function ruleWords(rule: unknown) {
  const r = obj(rule)
  const level = str(r.level)
  if (level === 'none') return 'no policy restricts it'
  if (level === 'catalog') return 'the model catalog'
  const where = level === 'organization' ? 'organization' : level === 'deployment' ? 'this Nexus server' : `${level} ${str(r.subject)}`.trim()
  return [where, str(r.list) && `${str(r.list)} list`, str(r.pattern)].filter(Boolean).join(' · ')
}

export default defineRest<'policy'>({
  'policy.view': async (target, rest) => view(await rest.get(pathOf(target))),
  'policy.save': async ({ rule, ...target }, rest) => view(await rest.put(pathOf(target as Target), rule)),
  'policy.test': async (body, rest) => {
    const a = obj(await rest.post('/v1/policies/test', body))
    return { allowed: bool(a.allowed), model: str(a.model) || str(a.requested) || body.model, reason: str(a.reason), rule: a.rule ? ruleWords(a.rule) : '', warnings: strings(a.warnings) }
  },
  'policy.controls': async ({ team }, rest) =>
    list(await rest.get(controlsOf(team)), 'controls').map((c) => ({ id: str(c.id), kind: str(c.kind), level: str(c.subjectLevel), subject: str(c.subject), models: strings(c.models), reason: str(c.reason), createdBy: str(c.createdBy), expiresAt: str(c.expiresAt) })),
  'policy.addControl': async ({ team, control }, rest) => void (await rest.post(controlsOf(team), control)),
  'policy.endControl': async ({ team, id }, rest) => void (await rest.delete(`${controlsOf(team)}/${seg(id)}`)),
  'policy.bots': async ({ team }, rest) => {
    try {
      const a = obj(await rest.get(rulesOf('bots', team)))
      const trustCap = a.trustCap === 'never' || a.trustCap === 'ask_first' || a.trustCap === 'trusted' ? a.trustCap : 'replies'
      return { enabled: bool(a.enabled), trustCap, crossOwnerMessaging: bool(a.crossOwnerMessaging) }
    } catch (error) {
      return absent(error)
    }
  },
  'policy.setBots': async ({ team, change }, rest) => void (await rest.put(rulesOf('bots', team), change)),
  'policy.meetings': async ({ team }, rest) => {
    try {
      const a = obj(await rest.get(rulesOf('meetings', team)))
      return { enabled: bool(a.enabled), externalGuests: a.externalGuests === 'internal_only' ? 'internal_only' : 'allowed', askBeforeExternals: bool(a.askBeforeExternals) }
    } catch (error) {
      return absent(error)
    }
  },
  'policy.setMeetings': async ({ team, change }, rest) => void (await rest.put(rulesOf('meetings', team), change)),
  'policy.models': async (_p, rest) =>
    list(await rest.get('/v1/models?status=all'), 'data', 'models').flatMap((m) => {
      const pricing = obj(m.pricing)
      return str(m.id)
        ? [
            {
              id: str(m.id),
              name: str(m.name) || str(m.id),
              provider: str(m.provider) || str(m.id).split('/')[0]!,
              description: str(m.description) || str(m.note),
              context: Number(m.context_window ?? 0) || 0,
              maxOutput: num(m.max_output_tokens) ?? 0,
              inputUsd: String(pricing.input ?? pricing.inputUsd ?? ''),
              outputUsd: String(pricing.output ?? pricing.outputUsd ?? ''),
              allowed: m.allowed !== false,
              comingSoon: m.status === 'coming_soon',
              service: m.status === 'supported' && Array.isArray(m.surfaces) && !m.surfaces.includes('chat'),
              surfaces: strings(m.surfaces),
              searches: m.web_search_usd != null,
              zdr: m.zdr === true,
            },
          ]
        : []
    }),
})
