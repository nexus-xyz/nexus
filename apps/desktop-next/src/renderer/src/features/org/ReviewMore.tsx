import { useId, useState } from 'react'
import { More, Row } from '@/features/settings'
import { Input, Select, Switch } from '@/ui'
import type { ReviewChoices, ReviewOutput } from '@shared/rest/repoReview'
import { ReviewRules } from './ReviewRules'

const FOUND = [{ value: 'nit', label: 'Everything' }, { value: 'minor', label: 'Minor and up' }, { value: 'major', label: 'Major and up' }, { value: 'blocker', label: 'Blocking only' }]
const AUTHORS = [{ value: 'everyone', label: 'Everyone' }, { value: 'only_listed', label: 'Only listed people' }, { value: 'opt_in', label: 'People who opt in' }]
const EMPTY = [{ value: 'summary', label: 'Post a summary' }, { value: 'one_line', label: 'Post one line' }, { value: 'none', label: 'Post nothing' }]
const OUTPUT: readonly { key: ReviewOutput; label: string; hint?: string }[] = [
  { key: 'change_summary', label: 'Start with a summary of the changes' },
  { key: 'suggestions', label: 'Suggest fixes in GitHub' },
  { key: 'cluster', label: 'One comment per issue', hint: 'When the same issue is in several places.' },
  { key: 'incremental', label: 'After a push, review only what changed' },
  { key: 'resolve_fixed', label: 'Resolve threads that are fixed' },
  { key: 'reply_classifier', label: 'Read replies with a model' },
]

const listed = (text: string) => text.split(',').map((one) => one.trim()).filter(Boolean)

interface Field { label: string; hint?: string; value: string; placeholder?: string; wide?: boolean; money?: boolean; right?(text: string): boolean; save(text: string): void }

/** Goes into the draft as somebody leaves the field. One that is not right stays, and says so. */
function Field({ label, hint, value, placeholder, wide, money, right = () => true, save, locked }: Field & { locked: boolean }) {
  const [text, setText] = useState<string>()
  const id = useId()
  const wrong = text !== undefined && !right(text)
  const width = wide ? 'w-64 max-w-full' : 'w-24'
  return (
    <Row label={label} hint={hint}>
      {money && <span className="text-sm text-muted-foreground">$</span>}
      <div className={width}>
        <Input id={id} aria-label={label} placeholder={placeholder} disabled={locked} aria-invalid={wrong} value={text ?? value} onChange={(event) => {
          setText(event.target.value)
          if (right(event.target.value)) save(event.target.value)
        }} onBlur={() => !wrong && setText(undefined)} />
      </div>
    </Row>
  )
}

const amount = (text: string) => /^\d+(\.\d{1,2})?$/.test(text) && Number(text) > 0
const count = (text: string) => /^[1-9]\d{0,6}$/.test(text)

/** What few repositories change. `set` puts it into the page's draft. */
export function ReviewMore({ repo, config, locked, connected, set }: { repo: string; config: ReviewChoices; locked: boolean; connected: boolean; set(change: Partial<ReviewChoices>): void }) {
  const { filters, output, caps, limits, model_plan: plan } = config
  const field = (one: Field) => <Field key={one.label} {...one} locked={locked} />
  const many = (label: string, value: string[], save: (next: string[]) => void, more?: Partial<Field>) => field({ label, value: value.join(', '), wide: true, save: (text) => save(listed(text)), ...more })
  return (
    <More holds={[]}>
      {many('Branches', filters.base_branches, (base_branches) => set({ filters: { ...filters, base_branches } }), { hint: 'Pull requests into these are reviewed.' })}
      {many('GitHub events', config.triggers, (triggers) => set({ triggers }))}
      <Row label="Whose pull requests">
        <Select label="Whose pull requests" disabled={locked} value={filters.authors.mode} options={AUTHORS} onValueChange={(mode) => set({ filters: { ...filters, authors: { ...filters.authors, mode } } })} />
      </Row>
      {many('Never review', filters.authors.exclude, (exclude) => set({ filters: { ...filters, authors: { ...filters.authors, exclude } } }), { placeholder: 'GitHub names' })}
      {many('Skip pull requests labeled', filters.skip_labels, (skip_labels) => set({ filters: { ...filters, skip_labels } }), { placeholder: 'Labels' })}
      <Row label="Comment on">
        <Select label="Comment on" disabled={locked} value={config.inline_min_severity} options={FOUND} onValueChange={(inline_min_severity) => set({ inline_min_severity })} />
      </Row>
      {config.mode === 'comment_and_check' && (
        <Row label="Fail the check on">
          <Select label="Fail the check on" disabled={locked} value={config.check_fails_on} options={FOUND} onValueChange={(check_fails_on) => set({ check_fails_on })} />
        </Row>
      )}
      <Row label="When nothing is found">
        <Select label="When nothing is found" disabled={locked} value={output.empty_review} options={EMPTY} onValueChange={(empty_review) => set({ output: { ...output, empty_review } as ReviewChoices['output'] })} />
      </Row>
      {OUTPUT.map(({ key, label, hint }) => (
        <Row key={key} label={label} hint={hint}>
          <Switch label={label} disabled={locked} checked={output[key]} onCheckedChange={(on) => set({ output: { ...output, [key]: on } })} />
        </Row>
      ))}
      <Row label="Learn from dismissed comments">
        <Switch label="Learn from dismissed comments" disabled={locked} checked={output.outcome_filter.enabled} onCheckedChange={(enabled) => set({ output: { ...output, outcome_filter: { ...output.outcome_filter, enabled } } as ReviewChoices['output'] })} />
      </Row>
      {many('Models', plan.review_mid, (review_mid) => set({ model_plan: { ...plan, review_mid } }), { placeholder: 'Chosen by Nexus', hint: 'The first that is available reviews.' })}
      {field({ label: 'Most per pull request', money: true, value: caps.per_pr_usd, right: amount, save: (per_pr_usd) => set({ caps: { ...caps, per_pr_usd } }) })}
      {field({ label: 'Most per hour', money: true, value: caps.per_hour_usd, right: amount, save: (per_hour_usd) => set({ caps: { ...caps, per_hour_usd } }) })}
      {field({ label: 'Most files', hint: 'Of a larger pull request, only a part is reviewed.', value: String(limits.max_files), right: count, save: (text) => set({ limits: { ...limits, max_files: Number(text) } }) })}
      {field({ label: 'Most changed lines', value: String(limits.max_diff_lines), right: count, save: (text) => set({ limits: { ...limits, max_diff_lines: Number(text) } }) })}
      {many('Rule folders', config.rules_paths, (rules_paths) => set({ rules_paths }))}
      {many('Files to read with every review', config.context_globs, (context_globs) => set({ context_globs }), { placeholder: 'docs/*.md' })}
      {connected && <ReviewRules repo={repo} locked={locked} />}
    </More>
  )
}
