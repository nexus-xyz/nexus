import { useState } from 'react'
import { Row, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Checkbox } from '@/ui'
import type { RuleDraft } from '@shared/rest/repoReview'

/** Rules that Review writes from what the repository says about itself. Nothing is kept until the person says so. */
export function ReviewRules({ repo, locked }: { repo: string; locked: boolean }) {
  const [drafts, setDrafts] = useState<RuleDraft[]>([])
  const [kept, setKept] = useState<string[]>([])
  const [why, setWhy] = useState('')
  const [action, setAction] = useState<'suggest' | 'keep'>()
  const save = useSave(['repository-review', repo])
  const off = locked || save.busy
  const write = () => void save.save(async () => {
    setAction('suggest')
    const found = await call('repoReview.draftRules', { repo })
    setDrafts(found.drafts)
    setKept(found.drafts.map(({ path }) => path))
    setWhy(found.drafts.length ? '' : found.why || 'Review found nothing to write a rule from.')
  })
  const keep = () => void save.save(async () => {
    setAction('keep')
    await call('repoReview.save', { repo, config: {}, keep: kept, drop: drafts.map(({ path }) => path).filter((path) => !kept.includes(path)) })
    setDrafts([])
  })
  return (
    <>
      <Row label="Starter rules" hint={why || 'Review reads how the repository is written and suggests up to eight rules.'}>
        {action === 'suggest' && save.error && (
          <span role="alert" className="max-w-80 text-sm text-destructive">Couldn&apos;t suggest rules. {save.error}</span>
        )}
        <Button size="sm" loading={save.busy && action === 'suggest'} disabled={off} onClick={write}>{drafts.length ? 'Suggest again' : 'Suggest rules'}</Button>
      </Row>
      {drafts.map(({ path, title, text }) => (
        <Row key={path} label={title} hint={<span className="block whitespace-pre-wrap">{text}</span>}>
          <Checkbox label={title} checked={kept.includes(path)} disabled={off} onCheckedChange={() => setKept(kept.includes(path) ? kept.filter((one) => one !== path) : [...kept, path])} />
        </Row>
      ))}
      {drafts.length > 0 && (
        <Row label={`${kept.length} of ${drafts.length} chosen`}>
          {action === 'keep' && save.error && save.status}
          <Button size="sm" variant="primary" loading={save.busy && action === 'keep'} disabled={off} onClick={keep}>{kept.length ? 'Keep these' : 'Keep none'}</Button>
        </Row>
      )}
    </>
  )
}
