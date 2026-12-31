import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUp, Bold, Code, Italic, Link, List, Paperclip, Sparkles, Strikethrough, Type, Users, X } from 'lucide-react'
import type { BoardPerson } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { Highlight, Icon, IconButton, LogoMarkSmall, Spinner, TextBox } from '@/ui'
import { attach, clearFiles, dropFile, useFiles } from '../files'
import { destination, send, setDraft, useDrafts, useMentions } from '../send'
import { navigate, useNavigation } from '@/models/navigation'
import { useRequestControls } from './RequestControls'
import { EMOJI, format, type Format, mentionAt, NEXUS } from '../text'
import { EmojiPicker } from './Emoji'
import { notify } from '@/models/notices'
import { type Mention, stored } from '../mentions'
import { useQuery } from '@tanstack/react-query'
import { call } from '@/services/platform'
import { useBoard } from '../access'
import { insertGroup } from '../groupMentions'
import { userOf } from '../people'

const FORMATS: [Format, string, typeof Bold][] = [
  ['bold', 'Bold', Bold],
  ['italic', 'Italic', Italic],
  ['strike', 'Strikethrough', Strikethrough],
  ['link', 'Link', Link],
  ['list', 'Bulleted list', List],
  ['code', 'Inline code', Code],
]
const NONE: never[] = []

/** Enter sends, Shift+Enter starts a line, and "@" offers people. */
export function Composer({ channel, re, placeholder, people }: { channel: string; re?: string; placeholder: string; people: readonly BoardPerson[] }) {
  const at = destination(channel, re)
  const text = useDrafts((drafts) => drafts[at] ?? '')
  const box = useRef<HTMLTextAreaElement>(null)
  const list = useId()
  const [caret, setCaret] = useState(0)
  const [chosen, setChosen] = useState(0)
  const [dismissed, setDismissed] = useState<number>()
  const mention = mentionAt(text, caret)
  const [formatting, setFormatting] = useState(false)
  // Restore the selection with this edit. A later frame could move it after the person already started typing.
  const pending = useRef<{ text: string; from: number; to: number } | null>(null)
  useLayoutEffect(() => {
    const edit = pending.current
    if (!edit) return
    pending.current = null
    if (!box.current || box.current.value !== edit.text) return
    box.current.focus()
    box.current.setSelectionRange(edit.from, edit.to)
  })
  const write = (edit: { text: string; from: number; to: number }, person?: Mention) => {
    pending.current = edit
    setCaret(edit.to)
    setDraft(at, edit.text, person)
  }
  const request = useRequestControls(channel, re, at, text, (next) => write({ text: next, from: next.length, to: next.length }))
  const board = useBoard()
  const groups = !!board && !channel.startsWith('dm/') && !!mention && mention.from !== dismissed
  const teams = useQuery({ queryKey: ['board', 'mentionTeams', board?.me], queryFn: () => call('teams.tree'), enabled: groups, staleTime: 60_000, retry: false })
  const resolving = useRef(false)
  const [loading, setLoading] = useState(false)
  const matches = mention && mention.from !== dismissed ? (request.mine ? [NEXUS, ...people.filter((person) => person.handle.toLowerCase() !== 'nexus')] : people).filter((p) => p.handle.toLowerCase().startsWith(mention.typed) || p.name.toLowerCase().startsWith(mention.typed)) : []
  const options: BoardPerson[] = groups ? [
    { actor: 'everyone', handle: 'everyone', name: 'Everyone in workspace' },
    ...(teams.data ?? []).map(({ slug, name }) => ({ actor: 'team:' + slug, handle: slug, name: 'Team · ' + name })),
  ].filter((p) => p.handle.toLowerCase().startsWith(mention.typed) || p.name.toLowerCase().startsWith('team · ' + mention.typed)) : []
  const split = Math.min(matches.length, Math.max(3, 6 - options.length))
  const offered = [...matches.slice(0, split), ...options, ...matches.slice(split)].slice(0, 6)
  const active = Math.min(chosen, offered.length - 1)
  const files = useFiles((all) => all[at] ?? NONE)
  const picker = useRef<HTMLInputElement>(null)
  const uploading = files.some((file) => !file.id)
  const ready = (text.trim() !== '' || files.length > 0) && !uploading && !request.blocked && !loading

  const insert = (put: string) => {
    const { selectionStart: from, selectionEnd: to } = box.current!
    write({ text: text.slice(0, from) + put + text.slice(to), from: from + put.length, to: from + put.length })
  }

  const put = async (person: BoardPerson) => {
    if (resolving.current) return
    if (groups && options.includes(person)) {
      resolving.current = true
      setLoading(true)
      try {
        let recipients = people
        if (person.actor !== 'everyone') {
          const team = await call('teams.get', { slug: person.handle })
          const members = new Set(team.members.map(({ userId }) => 'nexus:user:' + userId))
          recipients = people.filter(({ actor }) => members.has(actor))
        }
        if (!box.current || box.current.value !== text || box.current.selectionStart !== caret) return
        const edit = insertGroup(text, mention.from, caret, useMentions.getState()[at] ?? [], recipients, board.me)
        if (!edit) return notify('No new recipients available for this group.')
        pending.current = { text: edit.text, from: edit.caret, to: edit.caret }
        setCaret(edit.caret)
        setDraft(at, edit.text, undefined, edit.mentions)
      } catch {
        notify('Could not add this group. Check team access and message length.')
      } finally {
        resolving.current = false
        setLoading(false)
      }
      return
    }
    const next = `${text.slice(0, mention!.from)}@${person.handle} ${text.slice(caret)}`
    const end = mention!.from + person.handle.length + 2
    write({ text: next, from: end, to: end }, person === NEXUS ? undefined : { at: mention!.from, actor: person.actor, name: `@${person.handle}` })
  }
  const submit = () => {
    if (!ready || resolving.current) return
    const words = stored(text, useMentions.getState()[at] ?? []).trim()
    if (words.length > 10_000) return notify('Shorten the message to fit your mentions.')
    setDraft(at, '')
    clearFiles(at)
    const { route } = useNavigation.getState()
    request.reset()
    void send(channel, words, re, files.map((file) => file.id!), request.intent, (root) => {
      if (useNavigation.getState().route === route && route.name === 'channel') navigate('channel', { channel, thread: root })
    })
  }
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || request.key(event)) return
    if (offered.length > 0) {
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') setChosen((active + (event.key === 'ArrowDown' ? 1 : -1) + offered.length) % offered.length)
      else if (event.key === 'Enter' || event.key === 'Tab') put(offered[active]!)
      else if (event.key === 'Escape') setDismissed(mention!.from)
      else return
      return event.preventDefault()
    }
    if (event.key === 'Enter' && !event.shiftKey) {
      event.preventDefault()
      submit()
    }
  }
  return (
    <div data-composer className="relative mx-auto w-full max-w-lane px-4 pb-3 phone:px-3 phone:pb-(--page-foot)" onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) request.close() }}>
      {request.panel}
      {offered.length > 0 && (
        <div id={list} role="listbox" aria-label="People and groups" className="absolute bottom-full left-4 isolate z-10 mb-1 flex w-64 flex-col gap-px rounded-md bg-menu floats p-1 shadow-pop ring-1 ring-ring-menu">
          <Highlight of='[aria-selected="true"]' className="highlight-quick" />
          {offered.map((person, i) => (
            <button key={person.actor} id={`${list}-${i}`} type="button" role="option" aria-selected={i === active} onMouseDown={(e) => e.preventDefault()} onClick={() => put(person)} className="flex h-8 items-center gap-2 rounded-control px-2 text-left text-sm">
              {options.includes(person) ? <Users size={20} /> : person === NEXUS ? (
                <span aria-hidden="true" className="grid size-5 shrink-0 place-items-center rounded-md bg-foreground text-background">
                  <LogoMarkSmall className="size-3.5" />
                </span>
              ) : (
                <PersonAvatar person={userOf(person.actor)} name={person.name} size={20} />
              )}
              <span className="min-w-0 flex-1 truncate">{person.name}</span>
              <span className="text-xs text-faint">@{person.handle}</span>
            </button>
          ))}
        </div>
      )}
      <div
        className="transition-state rounded-lg bg-surface p-2 shadow-composer ring-1 ring-ring-composer focus-within:ring-ring-composer-focus"
        onDragOver={(e) => e.dataTransfer.types.includes('Files') && e.preventDefault()}
        onDrop={(e) => {
          if (!e.dataTransfer.files.length) return
          e.preventDefault()
          attach(at, e.dataTransfer.files)
        }}
      >
        {request.controls}
        <div role="toolbar" aria-label="Message tools" className="mb-1 flex flex-wrap items-center gap-0.5">
          <IconButton icon={Type} label="Formatting" size="sm" aria-pressed={formatting} active={formatting} onMouseDown={(event) => event.preventDefault()} onClick={() => setFormatting(!formatting)} />
          {formatting && FORMATS.map(([kind, label, icon]) => (
            <IconButton key={kind} icon={icon} label={label} size="sm" onMouseDown={(e) => e.preventDefault()} onClick={() => write(format(text, box.current!.selectionStart, box.current!.selectionEnd, kind))} />
          ))}
          {request.mine && !request.intent && <IconButton icon={Sparkles} size="sm" label="Mention Nexus" onClick={() => write({ text: `@nexus ${text}`, from: text.length + 7, to: text.length + 7 })} />}
          <EmojiPicker label="Emoji" onPick={(name) => insert(EMOJI[name]!)} />
          <IconButton icon={Paperclip} label="Attach files" size="sm" onClick={() => picker.current?.click()} />
          <input
            ref={picker}
            type="file"
            multiple
            hidden
            aria-label="Files to attach"
            onChange={(e) => {
              attach(at, e.target.files ?? [])
              e.target.value = ''
            }}
          />
        </div>
        {files.length > 0 && (
          <ul aria-label="Attached files" className="mb-1 flex flex-wrap gap-1">
            {files.map((file) => (
              <li key={file.key} className="flex h-7 items-center gap-1.5 rounded-control bg-well pr-1 pl-2 text-xs text-secondary">
                {file.id ? <Icon icon={Paperclip} size={12} /> : <Spinner size={12} />}
                <span className="max-w-48 truncate">{file.name}</span>
                <IconButton icon={X} label={`Remove ${file.name}`} size="sm" tooltip={false} onClick={() => dropFile(at, file.key)} />
              </li>
            ))}
          </ul>
        )}
        <div className="flex items-end gap-2">
        <TextBox
          ref={box}
          rows={1}
          aria-label={placeholder}
          aria-autocomplete="list"
          aria-controls={offered.length ? list : request.list}
          aria-activedescendant={offered.length ? `${list}-${active}` : request.option}
          placeholder={placeholder}
          value={text}
          maxLength={10_000}
          onChange={(e) => {
            request.close()
            setDismissed(undefined)
            setDraft(at, e.target.value)
            setCaret(e.target.selectionStart)
            setChosen(0)
          }}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
          onKeyDown={onKeyDown}
          onPaste={(e) => {
            if (!e.clipboardData.files.length) return
            e.preventDefault()
            attach(at, e.clipboardData.files)
          }}
          className="selectable max-h-40 min-h-7 flex-1 resize-none bg-transparent px-1 py-0.5 text-base outline-none field-sizing-content placeholder:text-faint phone:text-[16px] phone:placeholder:truncate"
        />
        <button type="button" aria-label="Send" disabled={!ready} onClick={submit} className="touch transition-state press flex size-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground hover:opacity-88 active:opacity-72 disabled:opacity-40">
          <Icon icon={ArrowUp} />
        </button>
        </div>
      </div>
    </div>
  )
}
