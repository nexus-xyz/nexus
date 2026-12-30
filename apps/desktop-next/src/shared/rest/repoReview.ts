import { defineRest } from './api'
import { list, nullIfMissing, num, type Obj, obj, query, str, strings } from './read'

export interface ReviewChoices {
  enabled: boolean
  mode: string
  effort: string
  include_drafts: boolean
  instructions: string | null
  /** The events of a pull request that start one, as GitHub calls them. */
  triggers: string[]
  model_plan: { triage: string[]; review_mid: string[]; review_strong: string[] }
  caps: { per_pr_usd: string; per_hour_usd: string }
  limits: { max_files: number; max_diff_lines: number }
  rules_paths: string[]
  context_globs: string[]
  inline_min_severity: string
  check_fails_on: string
  /** What is in these two and not named here goes back as it came. */
  filters: { authors: { mode: string; exclude: string[] }; base_branches: string[]; skip_labels: string[] }
  output: { empty_review: string; outcome_filter: { enabled: boolean } } & Record<ReviewOutput, boolean>
}
export type ReviewOutput = 'incremental' | 'resolve_fixed' | 'suggestions' | 'change_summary' | 'cluster' | 'reply_classifier'
/** A rule that Review wrote from what the repository says about itself, for a person to keep or drop. */
export interface RuleDraft {
  path: string
  title: string
  text: string
}

declare module './api' {
  interface RestApi {
    'repoReview.status': { params: { repo: string }; result: {
      config: ReviewChoices; configure: boolean; connected: boolean; headline: string
      grants: { action: string; granted: boolean | null }[]
    } | null }
    'repoReview.save': { params: { repo: string; config: Partial<ReviewChoices>; keep?: string[]; drop?: string[] }; result: void }
    'repoReview.draftRules': { params: { repo: string }; result: { drafts: RuleDraft[]; why: string } }
  }
}

const root = '/v1/robustness/review'
const several = (value: unknown, usual: string[] = []) => (Array.isArray(value) ? strings(value) : usual)
const flag = (value: unknown) => value === true

/** The stored settings, with what Review takes where it stored nothing. */
function choices(intent: Obj): ReviewChoices {
  const [plan, caps, limits, filters, output] = [intent.model_plan, intent.caps, intent.limits, intent.filters, intent.output].map(obj) as [Obj, Obj, Obj, Obj, Obj]
  const authors = obj(filters.authors)
  const outcome = obj(output.outcome_filter)
  return {
    enabled: intent.enabled !== false, mode: str(intent.mode) || 'shadow', effort: str(intent.effort) || 'quick',
    include_drafts: flag(intent.include_drafts), instructions: str(intent.instructions) || null,
    triggers: several(intent.triggers, ['opened', 'synchronize', 'ready_for_review']),
    model_plan: { triage: several(plan.triage), review_mid: several(plan.review_mid), review_strong: several(plan.review_strong) },
    caps: { per_pr_usd: str(caps.per_pr_usd) || '2', per_hour_usd: str(caps.per_hour_usd) || '20' },
    limits: { max_files: num(limits.max_files) ?? 150, max_diff_lines: num(limits.max_diff_lines) ?? 4000 },
    rules_paths: several(intent.rules_paths, ['.review-bot/rules']), context_globs: several(intent.context_globs),
    inline_min_severity: str(intent.inline_min_severity) || 'major', check_fails_on: str(intent.check_fails_on) || 'blocker',
    filters: { ...filters, authors: { ...authors, mode: str(authors.mode) || 'everyone', exclude: several(authors.exclude) }, base_branches: several(filters.base_branches, ['main']), skip_labels: several(filters.skip_labels) },
    output: {
      ...output, empty_review: str(output.empty_review) || 'summary', incremental: flag(output.incremental), resolve_fixed: flag(output.resolve_fixed), suggestions: flag(output.suggestions),
      change_summary: flag(output.change_summary), cluster: flag(output.cluster), reply_classifier: flag(output.reply_classifier), outcome_filter: { ...outcome, enabled: flag(outcome.enabled) },
    },
  }
}

/** Its header names it, between two lines of `---`. */
function ruleDraft(rule: Obj): RuleDraft {
  const path = str(rule.path)
  const text = str(rule.text)
  const parts = text.split(/^---\s*$/m)
  return { path, title: /^title:\s*(.+)$/m.exec(text)?.[1]?.trim() || path.split('/').pop()!.replace(/\.md$/, ''), text: (parts.length > 2 ? parts.slice(2).join('---') : text).trim() }
}
export default defineRest<'repoReview'>({
  'repoReview.status': async ({ repo }, rest) => {
    const status = obj(await rest.get(`${root}/status${query({ repo })}`).catch(nullIfMissing))
    const repository = obj(status.repository)
    if (status.contract !== 1 || str(repository.repo).toLowerCase() !== repo.toLowerCase()) return null
    return {
      config: choices(obj(repository.intent)),
      configure: obj(obj(status.viewer).can).configure === true,
      connected: repository.connected === true, headline: str(obj(status.effective).headline),
      grants: list(obj(status.organization).grants).map((grant) => ({ action: str(grant.action), granted: typeof grant.granted === 'boolean' ? grant.granted : null })),
    }
  },
  'repoReview.save': async ({ repo, config, keep, drop }, rest) => {
    const answer = obj(await rest.post(`${root}/connect`, { repo, ...(Object.keys(config).length && { config: JSON.stringify(config) }), ...(keep?.length && { accept_rules: keep.join(',') }), ...(drop?.length && { reject_rules: drop.join(',') }) }))
    if (answer.ok !== true || str(answer.repo).toLowerCase() !== repo.toLowerCase()) throw new Error('Refresh to check the repository settings.')
  },
  // One model call, over what the repository says about how it is written. Nothing changes until somebody keeps a rule.
  'repoReview.draftRules': async ({ repo }, rest) => {
    const answer = obj(await rest.post(`${root}/connect`, { repo, draft_rules: 'true' }))
    if (str(answer.drafts_error)) throw new Error(str(answer.drafts_error))
    return { drafts: list(answer.drafts).filter((rule) => str(rule.path) && str(rule.state) === 'proposed').map(ruleDraft), why: str(answer.drafts_skipped) }
  },
})
