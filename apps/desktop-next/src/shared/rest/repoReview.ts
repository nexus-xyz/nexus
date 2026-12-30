import { defineLater } from './api'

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

/** `who`: owner, owner_or_admin, operator (who runs Nexus) or author (of the pull request), as Gateway says it. */
export interface ReviewWarning {
  text: string
  who: string
  fix: string
}

declare module './api' {
  interface RestApi {
    'repoReview.status': { params: { repo: string }; result: {
      config: ReviewChoices; configure: boolean; connected: boolean; headline: string
      grants: { action: string; granted: boolean | null }[]
      /** What is saved and cannot run yet, with who can change that. */
      warnings: ReviewWarning[]
    } | null }
    'repoReview.save': { params: { repo: string; config: Partial<ReviewChoices>; keep?: string[]; drop?: string[] }; result: void }
    'repoReview.draftRules': { params: { repo: string }; result: { drafts: RuleDraft[]; why: string } }
  }
}

export default defineLater<'repoReview'>(
  { 'repoReview.status': true, 'repoReview.save': true, 'repoReview.draftRules': true },
  async () => (await import('./repoReview/calls')).default,
)
