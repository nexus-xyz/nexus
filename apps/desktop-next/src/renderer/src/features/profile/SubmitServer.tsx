import { type ReactNode, useState } from 'react'
import { Row, useSave } from '@/features/settings'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input, Segmented, Switch, Textarea } from '@/ui'
import { EMPTY_SERVER, serverItem, type ServerForm, slugOf } from '@shared/publishServer'
import type { Published } from '@shared/rest/published'
import { ShareItem } from './PublishedItems'

/** Puts an MCP server in the catalog, or its next version when the person published one at that address. */
export function SubmitServer({ published, close }: { published: Published[]; close(): void }) {
  const save = useSave(['skills', 'published'])
  const [form, setForm] = useState(EMPTY_SERVER)
  const [own, setOwn] = useState(false)
  // Nobody is told what is wrong with a field before they leave it.
  const [left, setLeft] = useState<Partial<Record<keyof ServerForm, boolean>>>({})
  const [done, setDone] = useState<Published>()
  const set = (change: Partial<ServerForm>) => setForm((now) => ({ ...now, ...change }))
  const made = serverItem(form)
  const problems = 'problems' in made ? made.problems : {}
  const taken = published.find((one) => one.slug === form.slug)
  const update = taken?.kind === 'mcp'
  const command = form.runs === 'command'
  const publish = () => void save.save(async () => setDone(await call('published.server', { form, update })))
  const at = (slug: string) => ({ slug, unlisted: published.some((one) => one.slug === slug && one.kind === 'mcp' && one.unlisted) })

  if (done) return (
    <Dialog open title="Published" onOpenChange={(open) => !open && close()} footer={<Button variant="primary" onClick={close}>Done</Button>}>
      <Row label={done.title} hint={done.handle ? (done.unlisted ? 'Only people with the link can open it.' : 'It is in the catalog.') : 'Choose a handle to get a link.'}><ShareItem item={done} /></Row>
    </Dialog>
  )
  const field = (key: 'title' | 'slug' | 'summary' | 'line' | 'names' | 'repository' | 'homepage' | 'about', label: string, more: { hint?: string; placeholder?: string; max?: number; long?: boolean; change?(text: string): void } = {}): ReactNode => {
    const wrong = left[key] ? problems[key] : undefined
    const props = {
      value: form[key], placeholder: more.placeholder, maxLength: more.max, 'aria-invalid': !!wrong,
      onBlur: () => setLeft((now) => ({ ...now, [key]: true })),
    }
    const change = more.change ?? ((text: string) => set({ [key]: text }))
    return (
      <FieldLabel label={label} hint={more.hint} error={wrong}>
        {more.long ? <Textarea {...props} rows={3} onChange={(event) => change(event.target.value)} /> : <Input {...props} onChange={(event) => change(event.target.value)} />}
      </FieldLabel>
    )
  }
  return (
    <Dialog open title="Submit an MCP server" description="Anyone can add it to their agents." cancel="Cancel" className="w-[min(560px,calc(100vw-32px))]" onOpenChange={(open) => !open && !save.busy && close()}
      footer={<Button variant="primary" loading={save.busy} disabled={'problems' in made || (!!taken && !update)} onClick={publish}>{update ? `Publish version ${(taken.version ?? 1) + 1}` : 'Publish'}</Button>}>
      <fieldset disabled={save.busy} className="scroll-y -mx-5 max-h-[60vh] space-y-4 px-5 py-1">
        {field('title', 'Name', { max: 80, change: (title) => set({ title, ...(!own && at(slugOf(title))) }) })}
        {field('slug', 'Address', {
          max: 48, change: (text) => { setOwn(true); set(at(text.toLowerCase())) },
          hint: update ? 'You published this server before. Its link and installs stay.' : taken ? 'You already published something at this address.' : undefined,
        })}
        {field('summary', 'Description', { max: 200 })}
        <Segmented label="How it runs" value={form.runs} options={[{ value: 'command', label: 'Command' }, { value: 'url', label: 'Web address' }]} onValueChange={(runs) => { set({ runs, line: '', names: '' }); setLeft((now) => ({ ...now, line: false, names: false })) }} />
        {field('line', command ? 'Command' : 'Web address', { placeholder: command ? 'npx -y @acme/mcp-server' : 'https://mcp.acme.com/mcp' })}
        {field('names', command ? 'Environment variables' : 'Headers', { placeholder: command ? 'ACME_API_KEY' : 'Authorization', hint: 'Names only. Each person enters their own values.' })}
        {field('repository', 'Repository', { placeholder: 'https://github.com/acme/mcp-server' })}
        {field('homepage', 'Website', { placeholder: 'https://acme.com/mcp' })}
        {field('about', 'About', { long: true, max: 4000 })}
        <div className="flex items-center justify-between text-sm">List publicly<Switch label="List publicly" checked={!form.unlisted} onCheckedChange={(on) => set({ unlisted: !on })} /></div>
      </fieldset>
      {save.error && <p role="alert" className="pt-3 text-sm text-destructive">Not published. {save.error}</p>}
    </Dialog>
  )
}
