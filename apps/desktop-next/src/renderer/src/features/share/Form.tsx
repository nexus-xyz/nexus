import { Building2, Globe, Mail, User, Users } from 'lucide-react'
import { useState } from 'react'
import { cn } from '@/lib/cn'
import { call } from '@/services/platform'
import { Button, Checkbox, Icon, type IconType, SearchField, Select, Switch, Textarea } from '@/ui'
import type { Audience, Choice as Named } from '@shared/rest/pages'
import type { SessionSharing } from '@shared/rest/share'
import { askOf, isOutside, startsWith, whoOf } from './choice'
import type { Run } from './ShareSession'

/** Who can open it from now on. The button is the only thing that shares. */
export function Form({ session, sharing, ends, busy, answers, run }: { session: string; sharing: SessionSharing; ends: { value: string; label: string }[]; busy: string; answers: boolean; run: Run }) {
  const { org, teams, blocked, now, me, domains, outsideMayContinue } = sharing
  const people = sharing.people.filter(({ id }) => id.toLowerCase() !== me.toLowerCase())
  const [choice, setChoice] = useState(() => startsWith(now, ends[0]!.value))
  const { audience } = choice
  const set = (part: Partial<typeof choice>) => setChoice({ ...choice, ...part })
  const ask = askOf(choice, sharing)
  const outside = isOutside(audience)
  const kinds: { kind: Audience; icon: IconType; title: string; detail: string; off?: string }[] = [
    ...(org
      ? [
          { kind: 'org' as const, icon: Building2, title: `Anyone at ${org}`, detail: 'Members sign in to open it. It shows in their Artifacts.' },
          { kind: 'teams' as const, icon: Users, title: 'Teams', detail: 'Members of the teams you choose, and of the teams under them', off: teams.length ? undefined : 'There are no teams yet.' },
          { kind: 'people' as const, icon: User, title: `People at ${org}`, detail: 'Members you choose', off: people.length ? undefined : 'Nobody else is a member yet.' },
        ]
      : []),
    { kind: 'external', icon: Mail, title: org ? `People outside ${org}` : 'People by email', detail: 'They sign in with the email you enter.', off: blocked.external },
    { kind: 'public', icon: Globe, title: 'Anyone with the link', detail: "No sign-in needed. Search engines don't list it.", off: blocked.public },
  ]
  const sends = typeof ask === 'string' ? undefined : ask

  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(e) => {
        e.preventDefault()
        if (sends && !answers) void run('share', () => call('share.set', { session, ask: sends }), "Couldn't share the session.")
      }}
    >
      <div role="radiogroup" aria-label="Who can open it" className="-mx-2 flex flex-col gap-px">
        {kinds.map(({ kind, icon, title, detail, off }) => (
          <button
            key={kind}
            type="button"
            role="radio"
            aria-checked={audience === kind}
            disabled={!!off || !!busy}
            className={cn('transition-state flex min-h-12 items-center gap-3 rounded-control px-2 py-1.5 text-left hover:bg-hover active:bg-pressed disabled:pointer-events-none', audience === kind && 'bg-selected', !!off && 'text-muted-foreground [&>svg]:opacity-50')}
            onClick={() => set({ audience: kind })}
          >
            <Icon icon={icon} className="text-icon" />
            <span className="flex min-w-0 flex-1 flex-col">
              <span className={cn('text-sm', !off && 'text-foreground')}>{title}</span>
              <span className="text-xs text-muted-foreground">{off ?? detail}</span>
            </span>
          </button>
        ))}
      </div>

      {audience === 'teams' && <Pick what="teams" all={teams} picked={choice.teams} onPick={(teams) => set({ teams })} />}
      {audience === 'people' && <Pick what="people" all={people} picked={choice.people} onPick={(people) => set({ people })} emails />}
      {audience === 'external' && (
        <div className="flex flex-col gap-1.5">
          <Textarea aria-label="Email addresses" placeholder="name@company.com, other@company.com" rows={2} className="min-h-14" value={choice.typed} onChange={(e) => set({ typed: e.target.value })} />
          {domains.length > 0 && <p className="text-xs text-muted-foreground">Allowed: {domains.join(', ')}</p>}
        </div>
      )}
      {audience === 'public' && (
        <div className="flex items-center gap-3">
          <span className="min-w-0 flex-1 text-sm text-foreground">Link expires</span>
          <Select label="Link expires" value={choice.expiry} options={ends} disabled={!!busy} onValueChange={(expiry) => set({ expiry })} />
        </div>
      )}
      {audience && (
        <div className="flex items-center gap-3">
          <span className="flex min-w-0 flex-1 flex-col text-sm text-foreground">
            Readers can continue in a copy
            <span className="text-xs text-muted-foreground">{outside && !outsideMayContinue ? 'Your organization turned this off for people outside it.' : 'The copy is theirs, and so is its cost.'}</span>
          </span>
          <Switch label="Readers can continue in a copy" checked={choice.allowContinue && (!outside || outsideMayContinue)} disabled={!!busy || (outside && !outsideMayContinue)} onCheckedChange={(allowContinue) => set({ allowContinue })} />
        </div>
      )}

      <div className="flex flex-col gap-3 border-t border-border pt-4">
        <p className="text-xs text-muted-foreground">
          They see every message so far, with your name{outside && org && ' and organization'}, and answers as written, also from connectors. New messages stay private until you share again.{now && ' Links you shared before stop working.'}
        </p>
        <div className="flex items-center gap-3">
          <span role="status" className="min-w-0 flex-1 text-xs break-words text-foreground">
            {answers ? 'Wait for the answer to end.' : typeof ask === 'string' ? (audience ? ask : '') : `${whoOf({ audience: ask.audience, teams: ask.teams ?? [], people: ask.people ?? [] }, sharing)} will be able to open it.`}
          </span>
          <Button type="submit" variant="primary" loading={busy === 'share'} disabled={!sends || !!busy || answers}>
            Share
          </Button>
        </div>
      </div>
    </form>
  )
}

const MANY = 6

function Pick({ what, all, picked, onPick, emails }: { what: string; all: readonly Named[]; picked: readonly string[]; onPick(picked: string[]): void; emails?: boolean }) {
  const [words, setWords] = useState('')
  const sought = words.trim().toLowerCase()
  // Somebody who left the organization is still in the share: they can be taken out, so they stay in the list.
  const gone = picked.filter((id) => !all.some((one) => one.id === id)).map((id) => ({ id, label: id }))
  const found = [...gone, ...all].filter(({ id, label }) => `${label} ${id}`.toLowerCase().includes(sought))
  return (
    <div className="flex flex-col gap-1">
      {all.length > MANY && <SearchField aria-label={`Search ${what}`} placeholder={`Search ${what}`} value={words} onChange={(e) => setWords(e.target.value)} />}
      <ul aria-label={what === 'teams' ? 'Teams' : 'People'} className="scroll-y max-h-44">
        {found.map(({ id, label }) => {
          const on = picked.includes(id)
          return (
            <li key={id}>
              <label className="flex min-h-9 items-center gap-3">
                <Checkbox label={label} checked={on} onCheckedChange={() => onPick(on ? picked.filter((one) => one !== id) : [...picked, id])} />
                <span className="min-w-0 truncate text-sm text-foreground">{label}</span>
                {emails && label !== id && <span className="min-w-0 truncate text-xs text-muted-foreground">{id}</span>}
              </label>
            </li>
          )
        })}
      </ul>
      {found.length === 0 && <p className="text-sm text-muted-foreground">Nothing matches.</p>}
    </div>
  )
}
