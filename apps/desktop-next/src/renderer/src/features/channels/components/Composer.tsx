import { useId, useRef, useState, type KeyboardEvent } from 'react'
import { ArrowUp, Bold, Code, Italic, Link, List, Paperclip, Strikethrough, X } from 'lucide-react'
import type { BoardPerson } from '@shared/rest/board'
import { PersonAvatar } from '@/features/faces'
import { Highlight, Icon, IconButton, Spinner, TextBox } from '@/ui'
import { attach, clearFiles, dropFile, useFiles } from '../files'
import { destination, send, setDraft, useDrafts } from '../send'
import { useTakesSessions } from '../board'
import { EMOJI, format, type Format, mentionAt, NEXUS } from '../text'
import { EmojiPicker } from './Emoji'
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
  const [caret, setCaret] = useState(0)
  const list = useId()
  const [chosen, setChosen] = useState(0)
  const [dismissed, setDismissed] = useState<number>()
  const mention = mentionAt(text, caret)
  const nexus = useTakesSessions(channel)
  const offered = mention && mention.from !== dismissed ? (nexus ? [NEXUS, ...people] : people).filter((p) => p.handle.toLowerCase().startsWith(mention.typed) || p.name.toLowerCase().startsWith(mention.typed)).slice(0, 6) : []
  const active = Math.min(chosen, offered.length - 1)
  const files = useFiles((all) => all[at] ?? NONE)
  const picker = useRef<HTMLInputElement>(null)
  const uploading = files.some((file) => !file.id)
  const ready = (text.trim() !== '' || files.length > 0) && !uploading

  /** Changes the text and puts the selection back in the box. */
  const write = (next: { text: string; from: number; to: number }) => {
    setDraft(at, next.text)
    requestAnimationFrame(() => {
      box.current?.focus()
      box.current?.setSelectionRange(next.from, next.to)
    })
  }
  const insert = (put: string) => {
    const { selectionStart: from, selectionEnd: to } = box.current!
    write({ text: text.slice(0, from) + put + text.slice(to), from: from + put.length, to: from + put.length })
  }

  const put = (person: BoardPerson) => {
    const next = `${text.slice(0, mention!.from)}@${person.handle} ${text.slice(caret)}`
    setDraft(at, next)
    const end = mention!.from + person.handle.length + 2
    requestAnimationFrame(() => {
      box.current?.setSelectionRange(end, end)
      setCaret(end)
    })
  }
  const submit = () => {
    if (!ready) return
    setDraft(at, '')
    clearFiles(at)
    void send(channel, text.trim(), re, files.map((file) => file.id!), nexus)
  }
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return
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
    <div className="relative mx-auto w-full max-w-lane px-4 pb-3">
      {offered.length > 0 && (
        <div id={list} role="listbox" aria-label="People" className="absolute bottom-full left-4 isolate z-10 mb-1 flex w-64 flex-col gap-px rounded-md bg-menu floats p-1 shadow-pop ring-1 ring-ring-menu">
          <Highlight of='[aria-selected="true"]' className="highlight-quick" />
          {offered.map((person, i) => (
            <button key={person.actor} id={`${list}-${i}`} type="button" role="option" aria-selected={i === active} onMouseDown={(e) => e.preventDefault()} onClick={() => put(person)} className="flex h-8 items-center gap-2 rounded-control px-2 text-left text-sm">
              <PersonAvatar person={userOf(person.actor)} name={person.name} size={20} />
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
        <div role="toolbar" aria-label="Formatting" className="mb-1 flex flex-wrap items-center gap-0.5">
          {FORMATS.map(([kind, label, icon]) => (
            <IconButton key={kind} icon={icon} label={label} size="sm" onMouseDown={(e) => e.preventDefault()} onClick={() => write(format(text, box.current!.selectionStart, box.current!.selectionEnd, kind))} />
          ))}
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
          aria-controls={offered.length ? list : undefined}
          aria-activedescendant={offered.length ? `${list}-${active}` : undefined}
          placeholder={placeholder}
          value={text}
          maxLength={10_000}
          onChange={(e) => {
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
          className="selectable max-h-40 min-h-7 flex-1 resize-none bg-transparent px-1 py-0.5 text-base outline-none field-sizing-content placeholder:text-faint"
        />
        <button type="button" aria-label="Send" disabled={!ready} onClick={submit} className="transition-state press flex size-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground hover:opacity-88 active:opacity-72 disabled:opacity-40">
          <Icon icon={ArrowUp} />
        </button>
        </div>
      </div>
    </div>
  )
}
