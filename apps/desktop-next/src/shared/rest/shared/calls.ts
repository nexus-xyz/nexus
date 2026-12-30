import { GatewayError } from '../../gateway'
import { defineRest } from '../api'
import { bool, list, num, obj, seg, str, strings } from '../read'
import { eventsOfShared } from './events'

const PICTURE_MS = 30_000

export default defineRest<'shared'>({
  'shared.read': async ({ id }, rest) => {
    const answer = obj(await rest.get(`/v1/artifacts/${seg(id)}`))
    const author = obj(answer.author)
    const version = num(answer.version) ?? 0
    const newer = answer.latest === false ? list(answer.versions).find((one) => one.status === 'active' && (num(one.version) ?? 0) > version) : undefined
    const models = strings(answer.models)
    return {
      title: str(answer.title) || 'Untitled',
      by: bool(answer.mine) ? 'you' : str(author.name) || str(author.email) || 'someone',
      at: str(answer.createdAt),
      models: models.length ? models : [str(obj(answer.session).model) || str(answer.model)].filter(Boolean),
      ...(answer.variant !== 'external' && num(answer.costUsd) !== undefined && { costUsd: num(answer.costUsd) }),
      continues: bool(answer.allowContinue) && answer.status !== 'revoked',
      ...(newer && { newer: { id: str(newer.id), version: num(newer.version) ?? 0 } }),
      hidden: num(answer.hiddenSources) ?? 0,
      events: eventsOfShared(answer),
    }
  },
  'shared.picture': async ({ id, picture }, rest) => (await rest.file(`/v1/artifacts/${seg(id)}/attachments/${seg(picture)}`, PICTURE_MS)).data,
  'shared.continue': async ({ id, outside }, rest) => {
    const go = async (body?: object) => obj(await rest.post(`/v1/artifacts/${seg(id)}/continue`, body))
    // From another organization the copy may be in any of the person's own: this one is where they are.
    const here = outside ? str(obj(await rest.get('/v1/tenants/me')).id) : ''
    const answer = await go(here ? { org: here } : undefined).catch((error: unknown) => {
      if (here && error instanceof GatewayError && error.code === 'stays_in_organization') return go()
      throw error
    })
    const session = str(answer.id)
    if (!session) throw new Error("Nexus didn't open a session for it. Try again.")
    const org = obj(answer.org)
    return { session, ...(org.current === false && { elsewhere: str(org.name) || 'another organization' }) }
  },
})
