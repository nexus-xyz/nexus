import { defineRest } from './api'
import { list, obj, query, str } from './read'

export interface ReviewChoices {
  enabled: boolean
  mode: string
  effort: string
  include_drafts: boolean
  instructions: string | null
}

declare module './api' {
  interface RestApi {
    'repoReview.status': { params: { repo: string }; result: {
      config: ReviewChoices; configure: boolean; connected: boolean; headline: string
      grants: { action: string; granted: boolean | null }[]
    } | null }
    'repoReview.save': { params: { repo: string; config: Partial<ReviewChoices> }; result: void }
  }
}

const root = '/v1/robustness/review'
export default defineRest<'repoReview'>({
  'repoReview.status': async ({ repo }, rest) => {
    const status = obj(await rest.get(`${root}/status${query({ repo })}`).catch(() => null))
    const repository = obj(status.repository)
    if (status.contract !== 1 || str(repository.repo).toLowerCase() !== repo.toLowerCase()) return null
    const intent = obj(repository.intent)
    return {
      config: {
        enabled: intent.enabled !== false, mode: str(intent.mode) || 'shadow', effort: str(intent.effort) || 'quick',
        include_drafts: intent.include_drafts === true, instructions: str(intent.instructions) || null,
      },
      configure: obj(obj(status.viewer).can).configure === true,
      connected: repository.connected === true, headline: str(obj(status.effective).headline),
      grants: list(obj(status.organization).grants).map((grant) => ({ action: str(grant.action), granted: typeof grant.granted === 'boolean' ? grant.granted : null })),
    }
  },
  'repoReview.save': async ({ repo, config }, rest) => {
    const answer = obj(await rest.post(`${root}/connect`, { repo, config: JSON.stringify(config) }))
    if (answer.ok !== true || str(answer.repo).toLowerCase() !== repo.toLowerCase()) throw new Error('Refresh to check the repository settings.')
  },
})
