import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { Loaded, One, Row, Section, useSave, useWeb } from '@/features/settings'
import { useAccess } from '@/models/access'
import { call } from '@/services/platform'
import { Badge, Button, EmptyState, Select, Switch, Textarea } from '@/ui'
import type { ReviewChoices } from '@shared/rest/repoReview'

export function ReviewSettings({ repo, back }: { repo: string; back(): void }) {
  const queryKey = ['repository-review', repo]
  const read = useQuery({ queryKey, queryFn: () => call('repoReview.status', { repo }) })
  const access = useAccess()
  const web = useWeb()
  const save = useSave(queryKey)
  const [draft, setDraft] = useState<Partial<ReviewChoices>>({})
  return (
    <One title={repo} from="Repositories" back={back}>
      <Loaded query={read} what="Review settings">
        {(state) => {
          if (!state) return <EmptyState title="Review settings are unavailable" />
          const edit = state.configure && access.can('review.configure')
          const config = { ...state.config, ...draft }
          const locked = !edit || save.busy
          return (
            <>
              <Section title="Review" hint={state.headline} action={save.status}>
                <Row label="Automatic reviews">
                  <Switch label="Automatic reviews" disabled={locked} checked={config.enabled} onCheckedChange={(enabled) => setDraft({ ...draft, enabled })} />
                </Row>
                <Row label="On GitHub">
                  <Select label="On GitHub" disabled={locked} value={config.mode} options={[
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
                <div className="space-y-3 py-3">
                  <Textarea aria-label="Review instructions" placeholder="Review instructions" disabled={locked} value={config.instructions ?? ''} onChange={(event) => setDraft({ ...draft, instructions: event.target.value || null })} />
                  {edit && <Button disabled={save.busy || (state.connected && !Object.keys(draft).length)} onClick={() => {
                    void save.save(() => call('repoReview.save', { repo, config: state.connected ? draft : config })).then((ok) => ok && setDraft({}))
                  }}>{state.connected ? 'Save' : 'Set up Review'}</Button>}
                </div>
              </Section>
              <Section title="GitHub permissions">
                {state.grants.map(({ action, granted }) => (
                  <Row label={action.replaceAll('_', ' ')} key={action}><Badge>{granted === null ? 'Unknown' : granted ? 'Allowed' : 'Not allowed'}</Badge></Row>
                ))}
                {!state.grants.length && <Row label="Permissions are unavailable" />}
              </Section>
            </>
          )
        }}
      </Loaded>
      {access.can('review.configure') && <Section>
        <Row label="Preview policy and advanced settings" open={() => web.open(`/repositories/review?repo=${encodeURIComponent(repo)}`)} away />
      </Section>}
    </One>
  )
}
