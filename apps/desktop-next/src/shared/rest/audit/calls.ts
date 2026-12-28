import { defineRest } from '../api'
import { list, obj, query, str, type Obj } from '../read'

const actorName = (actor: Obj) =>
  str(actor.email) || str(actor.userId) || (actor.keyId === 'github' ? 'GitHub' : actor.keyId === 'clerk' ? 'Sign-in provider' : 'Nexus')

export default defineRest<'audit'>({
  'audit.list': async (params, rest) => {
    const a = obj(await rest.get(`/v1/audit${query({ ...params, limit: 50 })}`))
    return {
      nextCursor: str(a.nextCursor),
      scope: str(a.scope),
      events: list(a.events)
        .filter((e) => str(e.id))
        .map((e) => {
          const actor = obj(e.actor)
          const target = obj(e.target)
          const metadata = obj(e.metadata)
          return {
            id: str(e.id),
            at: str(e.at),
            actor: actorName(actor),
            actorKind: str(actor.kind),
            action: str(e.action),
            targetType: str(target.type),
            targetId: str(target.id),
            targetSlug: str(target.slug),
            before: e.before ?? null,
            after: e.after ?? null,
            surface: str(e.surface),
            requestId: str(e.requestId),
            metadata: Object.keys(metadata).length ? metadata : null,
            raw: e,
          }
        }),
    }
  },
  'audit.csv': async (params, rest) => rest.get<string>(`/v1/audit/export.csv${query({ ...params })}`),
})
