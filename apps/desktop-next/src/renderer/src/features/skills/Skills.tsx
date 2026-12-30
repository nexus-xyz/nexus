import { useQuery, useQueryClient } from '@tanstack/react-query'
import { Ellipsis, Plus } from 'lucide-react'
import { useEffect, useRef, useState } from 'react'
import { confirm, Loaded, Note, One, Row, Section, useLinked, useSave, useWeb } from '@/features/settings'
import { brief } from '@/lib/brief'
import { visible } from '@/lib/visible'
import { useAccess } from '@/models/access'
import { navigate, replaceRoute, useNavigation } from '@/models/navigation'
import { notify } from '@/models/notices'
import { call, platform } from '@/services/platform'
import { Badge, Button, EmptyState, IconButton, Menu, MenuContent, MenuItem, MenuSeparator, MenuTrigger, Select, Textarea } from '@/ui'
import type { LibrarySkill, SkillDetail } from '@shared/rest/catalog'
import { PublishSkill } from './PublishSkill'
import { RequestForm, Requests } from './Requests'
import { decode, edited, invalid } from './text'

const TEMPLATE = '---\nname: my-skill\ndescription: Say what this skill does and when an agent should use it.\n---\n\n# my-skill\n\nWrite the instructions here.\n'

/** A request that the tab of requests opens on, once. */
let wanted = ''
const show = (id: string) => {
  wanted = id
  replaceRoute('settings', { section: 'skill-requests' })
}

export function Skills() {
  return <Yours onRequest={show} />
}

export function PromotionRequests() {
  // The Inbox opens one request (`request:<id>`), or those that the person sent (`mine`).
  const row = useNavigation((s) => (s.route.name === 'settings' ? (s.route.params as { row?: string }).row : undefined))
  const asked = row?.startsWith('request:') ? row.slice(8) : ''
  const [open, setOpen] = useState(() => wanted || asked)
  useEffect(() => void (wanted = ''), [])
  return <Requests open={open} setOpen={setOpen} mine={row === 'mine'} />
}

/** A skill's id, a new or imported text, or the list. */
type Open = { id: string; name: string } | { draft: string } | null

function Yours({ onRequest }: { onRequest(id: string): void }) {
  const local = platform().has.localEngine
  const skills = useQuery({ queryKey: ['skills', 'mine'], queryFn: () => call('catalog.mine') })
  // A Gateway without the catalog answers this with an error: there is then nothing to publish to.
  const published = useQuery({ queryKey: ['skills', 'published'], queryFn: () => call('catalog.published'), retry: false })
  const [open, setOpen] = useState<Open>(null)
  useLinked(skills.data, (one) => one.id, ({ id, name }) => setOpen({ id, name }))
  const [problem, setProblem] = useState('')
  const file = useRef<HTMLInputElement>(null)
  const pick = async (picked: File | undefined) => {
    if (!picked) return
    const read = decode(new Uint8Array(await picked.slice(0, 1024 * 1024 + 1).arrayBuffer()))
    if ('error' in read) return setProblem(read.error)
    setProblem('')
    setOpen({ draft: read.text })
  }
  if (open && 'draft' in open) return <Editor initial={open.draft} back={() => setOpen(null)} />
  if (open) return <Detail id={open.id} name={open.name} back={() => setOpen(null)} onRequest={onRequest} />
  return (
    <>
      <Loaded query={skills} what="your skills">
        {(all) => (
          <Section
            title="Your skills"
            anchor="yours"
            action={
              <span className="flex gap-2">
                <input ref={file} type="file" accept=".md,text/markdown" aria-label="Import SKILL.md" className="hidden" onChange={(e) => void pick(e.target.files?.[0]).finally(() => (e.target.value = ''))} />
                <Button size="sm" onClick={() => file.current?.click()}>
                  Import a file…
                </Button>
                <Button size="sm" icon={Plus} onClick={() => setOpen({ draft: TEMPLATE })}>
                  New skill
                </Button>
              </span>
            }
          >
            {problem && (
              <p role="alert" className="py-2 text-sm text-destructive">
                {problem}
              </p>
            )}
            {all.map((s) => (
              <Row key={s.id} label={s.name} open={() => setOpen({ id: s.id, name: s.name })} hint={`${brief(s.description)} · Version ${s.version}${day(s.updatedAt, ' · ')}`}>
                {published.data?.some((item) => item.slug === s.name) && <Badge tone="success">Published</Badge>}
              </Row>
            ))}
            {all.length === 0 && (
              <Row label="No skills yet" hint={local ? 'Write one, import a SKILL.md file, or import the skills you already use.' : 'Write one, or import a SKILL.md file.'}>
                {local && (
                  <Button size="sm" onClick={() => navigate('settings', { section: 'bring-setup' })}>
                    Import settings
                  </Button>
                )}
              </Row>
            )}
          </Section>
        )}
      </Loaded>
    </>
  )
}

const day = (at: string, before: string) => (at && !Number.isNaN(Date.parse(at)) ? `${before}${new Date(at).toLocaleDateString(undefined, { dateStyle: 'medium' })}` : '')

const useFile = (id: string, version: number) => useQuery({ queryKey: ['skills', 'file', id, version], queryFn: () => call('catalog.skillFile', { id, version }) })

/** Saves a version's file where the person says, exactly as it is. */
const saveSkill = (text: string) => call('app.saveText', { name: 'SKILL.md', text }).then((saved) => saved && notify('Saved SKILL.md.', { tone: 'success' }))

function Export({ id, version }: { id: string; version: number }) {
  const content = useFile(id, version).data?.content
  return (
    <Button size="sm" disabled={content === undefined} onClick={() => void saveSkill(content!)}>
      Export…
    </Button>
  )
}

/** One version's text, shown as it is and never as Markdown. */
function Text({ id, version }: { id: string; version: number }) {
  const file = useFile(id, version)
  return (
    <Loaded query={file} what="SKILL.md">
      {({ content }) => (
        <>
          {content.startsWith('\uFEFF') && <Note>This file starts with a hidden mark (BOM). Exporting keeps it.</Note>}
          <pre aria-label="SKILL.md text" tabIndex={0} className="selectable scroll-y max-h-[60vh] rounded-md bg-card p-4 font-hint text-sm shadow-sm ring-1 ring-ring-panel whitespace-pre-wrap">
            {visible(content.replace(/^\uFEFF/, ''))}
          </pre>
        </>
      )}
    </Loaded>
  )
}

function Detail({ id, name, back, onRequest }: { id: string; name: string; back(): void; onRequest(id: string): void }) {
  const detail = useQuery({ queryKey: ['skills', 'detail', id], queryFn: () => call('catalog.skill', { id }) })
  const [picked, setPicked] = useState<number | null>(null)
  /** The text and version Edit opened on: a version saved elsewhere since is refused, not overwritten. */
  const [editing, setEditing] = useState<{ content: string; base: number } | null>(null)
  const [asking, setAsking] = useState<number | null>(null)
  if (editing) return <Editor initial={editing.content} skill={{ id, base: editing.base, name: detail.data?.name ?? '' }} back={() => setEditing(null)} />
  if (!detail.data || asking)
    return (
      <One from="Your skills" back={asking ? undefined : back} title={name}>
        <Loaded query={detail} what="this skill">
          {(s) => <RequestForm skill={s} version={asking!} close={() => setAsking(null)} opened={onRequest} />}
        </Loaded>
      </One>
    )
  const skill = detail.data
  const version = picked ?? skill.version
  const made = (v: number) => `Version ${v}${day(skill.files.find((file) => file.version === v)?.createdAt ?? '', ' · ')}`
  return (
    <One
      from="Your skills"
      back={back}
      title={skill.name}
      hint={visible(skill.description)}
      action={<Actions skill={skill} version={version} back={back} edit={(content) => setEditing({ content, base: skill.version })} request={() => setAsking(version)} />}
    >
      <div className="mb-3 flex min-h-7 flex-wrap items-center gap-3 text-sm text-muted-foreground">
        {skill.versions.length > 1 ? <Select className="shrink-0" label="Version" value={String(version)} onValueChange={(v) => setPicked(Number(v))} options={skill.versions.map((v) => ({ value: String(v), label: made(v) }))} /> : made(version)}
        <Link name={skill.name} />
      </div>
      <Text key={version} id={id} version={version} />
    </One>
  )
}

/** The published one of this name, if there is one. */
function useLive(name: string) {
  const published = useQuery({ queryKey: ['skills', 'published'], queryFn: () => call('catalog.published'), retry: false })
  return { can: !!published.data, live: published.data?.find((item) => item.slug === name) }
}

/** Where a published skill is read. */
function Link({ name }: { name: string }) {
  const web = useWeb()
  const { live } = useLive(name)
  if (!live) return null
  return (
    <span className="ml-auto flex items-center gap-3 whitespace-nowrap">
      <Badge tone="success">Published</Badge>
      {live.handle && (
        <button type="button" className="underline" onClick={() => web.openSite(`/${live.handle}/${live.slug}`)}>
          View on the web
        </button>
      )}
    </span>
  )
}

function Actions({ skill, version, back, edit, request }: { skill: SkillDetail; version: number; back(): void; edit(content: string): void; request(): void }) {
  const client = useQueryClient()
  const { can } = useLive(skill.name)
  const [publishing, setPublishing] = useState(false)
  const content = useFile(skill.id, version).data?.content
  const file = skill.files.find((one) => one.version === version)
  const remove = () =>
    confirm({
      title: `Delete every version of ${skill.name}?`,
      body: 'New agents will no longer have this skill.',
      action: 'Delete every version',
      danger: true,
      run: async () => {
        await call('catalog.remove', { id: skill.id })
        // Forget it and leave first: a skill that is gone must not be read again.
        client.removeQueries({ queryKey: ['skills', 'detail', skill.id] })
        client.removeQueries({ queryKey: ['skills', 'file', skill.id] })
        back()
        await client.invalidateQueries({ queryKey: ['skills'] })
      },
    })
  return (
    <>
      <Button size="sm" variant="primary" disabled={content === undefined} onClick={() => edit(content!)}>
        Edit
      </Button>
      <Menu>
        <MenuTrigger asChild>
          <IconButton icon={Ellipsis} size="sm" label={`More for ${skill.name}`} />
        </MenuTrigger>
        <MenuContent align="end" width={260} className="max-w-80">
          <MenuItem onSelect={request}>Add to the library…</MenuItem>
          {can && <MenuItem disabled={content === undefined} onSelect={() => setPublishing(true)}>Publish as setup…</MenuItem>}
          <MenuItem disabled={content === undefined} onSelect={() => void saveSkill(content!)}>
            Export…
          </MenuItem>
          {file && (
            <MenuItem hint={`${file.bytes} bytes`} detail={<span className="break-all">{file.sha256}</span>} onSelect={() => void navigator.clipboard.writeText(file.sha256).then(() => notify('Copied the SHA-256.'))}>
              Copy SHA-256
            </MenuItem>
          )}
          <MenuSeparator />
          <MenuItem destructive onSelect={() => void remove()}>
            Delete…
          </MenuItem>
        </MenuContent>
      </Menu>
      {publishing && content !== undefined && <PublishSkill skill={skill} version={version} content={content} close={() => setPublishing(false)} />}
    </>
  )
}

function Editor({ initial, skill, back }: { initial: string; skill?: { id: string; base: number; name: string }; back(): void }) {
  const [text, setText] = useState(initial)
  const [problem, setProblem] = useState('')
  const save = useSave(['skills'])
  const submit = () => {
    const made = edited(text, initial)
    const why = 'error' in made ? made.error : invalid(made.text, skill ? initial : '')
    setProblem(why)
    if (why || !('text' in made)) return
    void save.save(() => call('catalog.save', { content: made.text, id: skill?.id, base: skill?.base }), skill ? 'Saved the next version.' : 'Skill created.').then((ok) => ok && back())
  }
  return (
    <One from="Your skills" title={skill ? `Next version of ${skill.name}` : 'Create a skill'} hint="A name and a description between --- lines, then the instructions. At most 1 MiB." action={save.status}>
      <Textarea aria-label="SKILL.md" value={text} onChange={(e) => (setText(e.target.value), setProblem(''))} className="h-[50vh] font-hint text-sm" />
      {problem && (
        <p role="alert" className="mt-2 text-sm text-destructive">
          {problem}
        </p>
      )}
      <div className="mt-3 flex justify-end gap-2">
        <Button variant="ghost" onClick={back}>
          Cancel
        </Button>
        <Button variant="primary" loading={save.busy} onClick={submit}>
          {skill ? 'Save next version' : 'Create skill'}
        </Button>
      </div>
    </One>
  )
}

export function SkillLibrary() {
  const access = useAccess()
  const library = useQuery({ queryKey: ['skills', 'library'], queryFn: () => call('catalog.library') })
  const mine = useQuery({ queryKey: ['skills', 'mine'], queryFn: () => call('catalog.mine') })
  const [open, setOpen] = useState<LibrarySkill | null>(null)
  const from = (s: LibrarySkill) => `${s.scope === 'team' ? `Team ${access.teams.find((t) => t.id === s.teamId)?.name ?? s.teamId}` : 'The organization'} · Version ${s.version}${day(s.approvedAt, ' · Approved ')}`
  if (open) {
    return (
      <One from="Library" back={() => setOpen(null)} title={open.name} hint={`${from(open)} · Read-only`}>
        <div className="mb-3 flex justify-end">
          <Export id={open.id} version={open.version} />
        </div>
        <Text id={open.id} version={open.version} />
      </One>
    )
  }
  return (
    <Loaded query={library} what="the library">
      {(all) =>
        all === null ? (
          <EmptyState title="The skill library isn't available" description="Your Nexus server needs an update first." />
        ) : (
          <Section foot="Shows approved versions only. They can't be edited.">
            {all.map((s) => (
              <Row
                key={s.id}
                label={s.name}
                open={() => setOpen(s)}
                hint={`${brief(s.description)} · ${from(s)}${mine.data?.some((m) => m.name === s.name) ? '. You have a skill with this name. If the two are different, agents use neither.' : ''}`}
              />
            ))}
            {all.length === 0 && <Row label="The library is empty" hint="Open a skill of yours and choose Add to the library." />}
          </Section>
        )
      }
    </Loaded>
  )
}
