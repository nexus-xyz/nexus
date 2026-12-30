import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { actionName } from '@/features/connector-actions'
import { Block, Loaded, Note, One, Row, Section, useSave } from '@/features/settings'
import { useAccess } from '@/models/access'
import { navigate } from '@/models/navigation'
import { call } from '@/services/platform'
import { Badge, Button, EmptyState, Select, Switch, Textarea } from '@/ui'
import type { ReviewChoices } from '@shared/rest/repoReview'
import { ReviewMore, useReviewFields } from './ReviewMore'
import { whoFixes } from './reviewWarnings'

export function ReviewSettings({ repo, back }: { repo: string; back(): void }) {
  const queryKey = ['repository-review', repo]
  const read = useQuery({ queryKey, queryFn: () => call('repoReview.status', { repo }) })
  const access = useAccess()
  const save = useSave(queryKey)
  const fields = useReviewFields()
  const [draft, setDraft] = useState<Partial<ReviewChoices>>({})
  return (
    <One title={repo} from="Repositories" back={back}>
      <Loaded query={read} what="Review settings">
        {(state) => {
          if (!state) return <EmptyState title="Review settings are unavailable" />
          const edit = state.configure && access.can('review.configure')
          const config = { ...state.config, ...draft }
          const locked = !edit || save.busy
          const checksOff = config.mode === 'comment_and_check' && state.grants.some(({ action, granted }) => action === 'check_run' && granted === false)
          return (
            <>
              {access.known && !edit && <Note>You can read these review settings but can&apos;t change them.</Note>}
              {state.warnings.length > 0 && (
                <Section title="Saved, but not running">
                  {state.warnings.map((warning) => (
                    <Row key={warning.text} label={warning.text} hint={whoFixes(warning, { owner: edit, admin: access.can('policy.manage') })} />
                  ))}
                </Section>
              )}
              <Section title="Review" hint={state.headline}>
                <Row label="Automatic reviews">
                  <Switch label="Automatic reviews" disabled={locked} checked={config.enabled} onCheckedChange={(enabled) => setDraft({ ...draft, enabled })} />
                </Row>
                <Row label="On GitHub" hint={checksOff ? `Nexus isn’t allowed to create checks.${access.can('policy.manage') ? ' Change permissions below.' : ''}` : undefined}>
                  <Select label="On GitHub" disabled={locked} value={config.mode} options={[
                    // eslint-disable-next-line no-restricted-syntax -- Gateway calls the mode that never posts to GitHub shadow.
                    { value: 'shadow', label: 'Post nothing' }, { value: 'comment', label: 'Comment' }, { value: 'comment_and_check', label: 'Comment and check' },
                  ]} onValueChange={(mode) => setDraft({ ...draft, mode })} />
                </Row>
                <Row label="Effort">
                  <Select label="Effort" disabled={locked} value={config.effort} options={[
                    { value: 'quick', label: 'Quick' }, { value: 'standard', label: 'Standard' }, { value: 'deep', label: 'Deep' },
                  ]} onValueChange={(effort) => setDraft({ ...draft, effort })} />
                </Row>
                <Row label="Include draft pull requests">
                  <Switch label="Include draft pull requests" disabled={locked} checked={config.include_drafts} onCheckedChange={(include_drafts) => setDraft({ ...draft, include_drafts })} />
                </Row>
                <Block label="Review instructions">
                  <Textarea aria-label="Review instructions" disabled={locked} value={config.instructions ?? ''} onChange={(event) => setDraft({ ...draft, instructions: event.target.value || null })} />
                </Block>
              </Section>
              <ReviewMore fields={fields} repo={repo} config={config} locked={locked} connected={state.connected} set={(change) => setDraft({ ...draft, ...change })} />
              {edit && (
                <div className="mb-5 flex items-center gap-3">
                  <Button variant="primary" loading={save.busy} disabled={fields.invalid || (state.connected && !Object.keys(draft).length)} onClick={() => {
                    void save.save(() => call('repoReview.save', { repo, config: state.connected ? draft : config })).then((ok) => {
                      if (ok) {
                        fields.clear()
                        setDraft({})
                      }
                    })
                  }}>{state.connected ? 'Save' : 'Set up Review'}</Button>
                  {fields.invalid ? <span role="status" className="text-sm text-destructive">Check the limits in More options.</span> : save.status}
                </div>
              )}
              <Section title="GitHub permissions">
                {state.grants.map(({ action, granted }) => (
                  <Row label={actionName('github', action)} key={action}><Badge>{granted === null ? 'Unknown' : granted ? 'Allowed' : 'Not allowed'}</Badge></Row>
                ))}
                {access.can('policy.manage') && <Row label="Change permissions" open={() => navigate('settings', { section: 'connector-rules' })} />}
                {!state.grants.length && <Row label="Permissions are unavailable" />}
              </Section>
            </>
          )
        }}
      </Loaded>
    </One>
  )
}
