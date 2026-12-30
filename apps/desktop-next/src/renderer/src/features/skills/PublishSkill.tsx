import { useQuery } from '@tanstack/react-query'
import { useState } from 'react'
import { useSave, useWeb } from '@/features/settings'
import { failed, notify } from '@/models/notices'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input, Switch } from '@/ui'
import type { MySkill } from '@shared/rest/catalog'

export function PublishSkill({ skill, version, content, close }: { skill: MySkill; version: number; content: string; close(): void }) {
  const web = useWeb()
  const save = useSave(['skills', 'published'])
  const mine = useQuery({ queryKey: ['skills', 'published'], queryFn: () => call('catalog.published') })
  const [title, setTitle] = useState(skill.name.slice(0, 80))
  const [slug, setSlug] = useState(skill.name.slice(0, 48).replace(/-$/, ''))
  const [summary, setSummary] = useState(skill.description.replace(/\s+/g, ' ').slice(0, 200))
  const [listed, setListed] = useState<boolean>()
  const [link, setLink] = useState('')
  const existing = mine.data?.find((one) => one.slug === slug)
  const visible = listed ?? !existing?.unlisted
  const validSlug = /^[a-z0-9]+(-[a-z0-9]+)*$/.test(slug)
  const valid = !!mine.data && title.trim() && summary.trim() && validSlug
  const publish = () => void save.save(async () => {
    const result = await call('catalog.publish', {
      id: skill.id, name: skill.name, description: skill.description, version,
      details: { title: title.trim(), slug, summary: summary.trim(), visibility: visible ? 'public' : 'unlisted', update: !!existing },
    })
    if (result.handle && slug === skill.name) close()
    else if (result.handle) setLink(`${web.site}/${encodeURIComponent(result.handle)}/${encodeURIComponent(result.slug)}`)
    else { notify('Published. Choose a handle to get the link.'); close() }
  })
  if (link) return (
    <Dialog open title="Skill published" onOpenChange={(open) => !open && close()}>
      <span className="selectable break-all">{link}</span>
      <Button onClick={() => void navigator.clipboard.writeText(link).then(() => notify('Copied'), failed("Couldn't copy the link"))}>Copy link</Button>
    </Dialog>
  )
  return (
    <Dialog open title="Publish a skill" description="Anyone with the link can read and add this version." cancel="Cancel" onOpenChange={(open) => !open && !save.busy && close()}
      footer={<Button variant="primary" loading={save.busy} disabled={!valid} onClick={publish}>{existing ? 'Update publication' : 'Publish'}</Button>}>
      <fieldset className="space-y-3 text-sm" disabled={save.busy}>
        <FieldLabel label="Title" hint={title.trim() ? undefined : 'Enter a title.'}>
          <Input value={title} aria-invalid={!title.trim()} maxLength={80} onChange={(e) => setTitle(e.target.value)} />
        </FieldLabel>
        <FieldLabel label="Address ending" hint={validSlug ? undefined : 'Use lowercase letters, numbers and single hyphens between them.'}>
          <Input value={slug} aria-invalid={!validSlug} maxLength={48} onChange={(e) => { setSlug(e.target.value); setListed(undefined) }} />
        </FieldLabel>
        {existing && <p>This replaces your published setup at this address.</p>}
        <FieldLabel label="Description" hint={summary.trim() ? undefined : 'Enter a description.'}>
          <Input value={summary} aria-invalid={!summary.trim()} maxLength={200} onChange={(e) => setSummary(e.target.value)} />
        </FieldLabel>
        <div className="flex justify-between">List publicly<Switch label="List publicly" checked={visible} onCheckedChange={setListed} /></div>
      </fieldset>
      <details className="text-sm"><summary>Review SKILL.md · Version {version}</summary><pre className="selectable mt-2 whitespace-pre-wrap break-all">{content}</pre></details>
      {save.error && <p role="alert" className="text-sm text-destructive">{save.error}</p>}
    </Dialog>
  )
}
