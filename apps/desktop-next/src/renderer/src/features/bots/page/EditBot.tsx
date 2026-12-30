import { useState } from 'react'
import type { Bot } from '@shared/rest/bots'
import { samePerson, scopedStore } from '@/models/scope'
import { call } from '@/services/platform'
import { Button, Dialog, FieldLabel, Input, Select, Textarea } from '@/ui'
import { keep } from '../api'
import { ProjectPicker, useBotProjects } from '../ProjectPicker'
import { NAME_MAX, refusalLine } from '../rules/bots'
import { changesOf, type Edit, editOf, type Field, FIELD_WORDS, meet } from '../rules/edit'
import { raiseAsks, TRUST } from '../rules/trust'
import { TrustPicker } from '../TrustPicker'
import { useProjectNames } from './projectNames'

type Refusal = { status?: number; code?: string | null; message: string }
const reveal = (message: HTMLElement | null) => message?.scrollIntoView?.({ block: 'nearest' })

const VISIBILITY = [
  { value: 'projects', label: 'Project members' },
  { value: 'private', label: 'Only me' },
] as const
/** What was typed and is not saved, by bot: leaving the page loses nothing. */
const useDrafts = scopedStore<Record<string, { opened: Edit; typed: Edit } | undefined>>(() => ({}))

/** A bot's name, instructions and projects. What it keeps is what the server has: it closes only after its yes. */
export function EditBot({ bot, close }: { bot: Bot; close(): void }) {
  const [start] = useState(() => useDrafts.getState()[bot.id] ?? { opened: editOf(bot), typed: editOf(bot) })
  const [{ opened, typed }, setForm] = useState(start)
  const [saving, setSaving] = useState(false)
  const [refusal, setRefusal] = useState<string>()
  const [clash, setClash] = useState<{ fields: Field[]; theirs: Edit }>()
  const [asked, setAsked] = useState<string>()
  const projects = useBotProjects()
  const names = useProjectNames()
  const dirty = Object.keys(changesOf(opened, typed)).length > 0

  const put = (form: { opened: Edit; typed: Edit }) => {
    setForm(form)
    useDrafts.setState({ [bot.id]: form })
  }
  const set = (change: Partial<Edit>) => {
    if (change.trust) setAsked(undefined)
    put({ opened, typed: { ...typed, ...change } })
  }
  const done = () => {
    useDrafts.setState({ [bot.id]: undefined })
    close()
  }

  const save = async () => {
    if (saving) return
    const wrong = !typed.name.trim() ? 'Give the bot a name.' : !typed.job.trim() && opened.job.trim() ? 'Write instructions for the bot.' : undefined
    setRefusal(wrong)
    if (wrong) return
    // Asked once: the second press is the yes.
    const question = raiseAsks(bot.name, opened.trust, typed.trust)
    if (question && question !== asked) return setAsked(question)
    setSaving(true)
    const same = samePerson()
    try {
      // Read first: somebody else may have changed it since the form opened.
      const latest = await call('bots.get', { bot: bot.id })
      if (!same()) return
      if (!latest) return void setRefusal("This bot isn't available any more.")
      keep(latest)
      const theirs = editOf(latest)
      const met = meet(opened, typed, theirs)
      put({ opened: theirs, typed: met.typed })
      if (met.clash.length) return void setClash({ fields: met.clash, theirs })
      const change = changesOf(theirs, met.typed)
      if (Object.keys(change).length) {
        const saved = await call('bots.change', { bot: bot.id, change })
        if (!same()) return
        keep(saved)
      }
      done()
    } catch (error) {
      if (same()) setRefusal(refusalLine(error as Refusal, bot.agent, bot.model))
    } finally {
      setSaving(false)
    }
  }

  const shown = (field: Field, edit: Edit) => (field === 'projects' ? edit.projects.map(names).join(', ') || 'None' : field === 'trust' ? TRUST.find(({ value }) => value === edit.trust)?.label : field === 'audience' ? VISIBILITY.find(({ value }) => value === edit.audience)!.label : edit[field])
  return (
    <Dialog
      open
      // A press beside it or Esc does not throw away what was typed. Cancel does.
      onOpenChange={(open) => !open && !saving && !dirty && done()}
      title={`Edit ${bot.name}`}
      className="w-[min(560px,calc(100vw-32px))]"
      footer={
        <>
          <Button disabled={saving} onClick={done}>
            Cancel
          </Button>
          <Button variant="primary" loading={saving} disabled={!dirty} onClick={() => (setClash(undefined), void save())}>
            {clash ? 'Save mine' : asked ? 'Allow and save' : 'Save'}
          </Button>
        </>
      }
    >
      {!bot.nexus && (
        <FieldLabel label="Name">
          <Input maxLength={NAME_MAX} value={typed.name} onChange={(event) => set({ name: event.target.value })} />
        </FieldLabel>
      )}
      <FieldLabel label="Instructions">
        <Textarea rows={8} value={typed.job} onChange={(event) => set({ job: event.target.value })} />
      </FieldLabel>
      {(projects.length > 0 || typed.projects.length > 0) && (
        <div className="flex flex-col gap-1.5">
          <span className="text-sm font-medium text-foreground">Projects</span>
          <ProjectPicker picked={typed.projects} onChange={(picked) => set({ projects: picked })} />
        </div>
      )}
      {!bot.nexus && bot.owner === 'person' && bot.audience && bot.audience !== 'unknown' && (
        <div className="flex flex-col gap-1.5">
          <span className="text-sm font-medium text-foreground">Visibility</span>
          <Select<Edit['audience']> className="w-full" label="Visibility" value={typed.audience} onValueChange={(audience) => set({ audience })} options={[...VISIBILITY]} />
        </div>
      )}
      {typed.trust !== 'unknown' && (
        <div className="flex flex-col gap-1.5">
          <span className="text-sm font-medium text-foreground">Trust</span>
          <TrustPicker value={typed.trust} onChange={(trust) => set({ trust })} />
        </div>
      )}
      {asked && (
        <p ref={reveal} role="alert" className="text-sm font-medium text-foreground">
          {asked}
        </p>
      )}
      {clash && (
        <div ref={reveal} role="alert" className="flex flex-col items-start gap-2 rounded-md bg-card p-3 text-sm ring-1 ring-ring-panel">
          <p className="text-foreground">Someone else changed this bot while you were editing.</p>
          {clash.fields.map((field) => (
            <p key={field} className="selectable scroll-y max-h-32 w-full break-words whitespace-pre-wrap text-muted-foreground">
              Their {FIELD_WORDS[field]}: {shown(field, clash.theirs)}
            </p>
          ))}
          <Button
            size="sm"
            onClick={() => {
              put({ opened, typed: { ...typed, ...Object.fromEntries(clash.fields.map((field) => [field, clash.theirs[field]])) } })
              setClash(undefined)
            }}
          >
            Use theirs
          </Button>
        </div>
      )}
      {refusal && (
        <p ref={reveal} role="alert" className="text-sm text-destructive">
          {refusal}
        </p>
      )}
    </Dialog>
  )
}
