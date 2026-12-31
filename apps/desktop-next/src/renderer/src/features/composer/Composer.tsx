import { type ClipboardEvent, type KeyboardEvent, memo, type ReactNode, Suspense, useCallback, useEffect, useId, useLayoutEffect, useMemo, useRef, useState } from 'react'
import { Plus } from 'lucide-react'
import { dropReplies, keepDraft, onDraft, readDraft, repliesOf, restoreStashed, stash, stashed, takeSent, useReplies } from '@/models/drafts'
import { cursorWanted } from '@/models/box'
import { usePhone } from '@/models/settings'
import { keysLabel } from '@/models/keys'
import { follows, letGo, sending, useSending } from '@/models/sending'
import { samePerson } from '@/models/scope'
import { Dictate, useInvite } from '@/features/dictation'
import { withQuotes } from '@/lib/quote'
import { failed, notify } from '@/models/notices'
import { commands, part } from '@/models/registry'
import { Slot } from '@/models/registry/Slot'
import { commentsOf, promptText, removeComments, useCommentCount } from '@/models/workbench/comments'
import { cn } from '@/lib/cn'
import { IconButton, TextBox } from '@/ui'
import { joinRefs, type Ref, splitRefs } from '@/lib/artifactRefs'
import { Chips } from './Chips'
import { Refs } from './Refs'
import { Replies } from './Replies'
import { Box, PHONE_FIELD, SendButton, Shell, StopButton, Tools, Tray } from './shell'
import { Stash } from './Stash'
import { addFiles, cloudStop, filesOf, NEXUS_NO_FILES, removeFile, useFiles } from './files'
import type { SuggestionsProps } from './Suggestions'
import { type Suggestion, useSuggestions } from './sources'
import type { ProjectFiles } from './projectFiles'
import { complete, needsWords, recall, type Recall, wordAt, type Word } from './words'
import type { Pill, Pills } from './pills'
import type * as PillsModule from './pills'
import type { PillLayer as PillLayerType } from './PillLayer'

/** The box's words and pills, and the message they stand for. */
interface Marked {
  body: string
  shown: string
  pills: Pill[]
}

/** Words that may name a session, file or folder. */
const MAY_MENTION = /@|\]\(session:/
/** What the box does with pills loads with the first mention: most messages have none. */
let pillsModule: typeof PillsModule | undefined
const loadPills = () => import('./pills').then((m) => (pillsModule = m))
/** What the box shows of a message. */
const boxWords = (body: string) => pillsModule?.pillsOf(body).shown ?? body

/** A key pressed in the box does not draw it. */
const Microphone = memo(Dictate)

export interface ComposerProps {
  /** Whose draft this is: a session's id, or `home`. */
  draft: string
  session?: string
  placeholder: string
  /** The same in fewer words, for one line of a phone. */
  brief?: string
  /** A turn runs: an empty composer offers Stop, and a message goes to the queue. */
  busy?: boolean
  /** Sending has to wait, such as while a session starts. Typing does not. */
  blocked?: boolean
  /** Why it cannot be sent now, in words. */
  why?: string
  /** What to do is said under the box: the reason is not written in it. It still names Send and is read out. */
  quiet?: boolean
  /** Send was pressed while it is blocked. */
  onBlocked?(): void
  /** Nexus reads it: it has commands and mentions of its own, and takes no files. */
  nexus?: boolean
  /** It goes to a cloud session, which does not take every file. */
  cloud?: boolean
  /** With no session yet: the project whose files "@" finds. */
  projectFiles?: ProjectFiles
  /** What a pressed message waits for. */
  note?: string
  /** Two rows of text and the buttons under them, also while it is empty. */
  tall?: boolean
  /** The tray, left: where the message goes. */
  where?: ReactNode
  /** On a phone: what `where` has no room for. */
  rest?: ReactNode
  /** The tray, right: who answers and how, and what is left to pay with. */
  children?: ReactNode
  /** What the person sent before, the oldest first: Up and Down walk it. Read when a key asks for it. */
  history?: () => readonly string[]
  /** A next message to offer while the field is empty. Tab takes it. */
  suggestion?: string
  /** `now`: a turn runs, and the agent reads this at its next step. With Mod+Enter it waits for the turn's end. False or a rejection leaves the text and the files in place. */
  onSend(text: string, now: boolean): void | boolean | Promise<void | boolean>
  onStop?(): void
  /** Enter with nothing to send, `now` with the send-now key. True when it did something. */
  onEmptyEnter?(now: boolean): boolean
}

/** A paste longer than this becomes a file, so the message stays readable. */
const LONG_PASTE = 8_000

/** One line of text with its padding. A field that is taller has wrapped. */
const ONE_LINE = 44

const Suggestions = part<SuggestionsProps>(() => import('./Suggestions').then((m) => m.Suggestions))
/** Until it is here the box shows its own words, without pills. */
const PillLayer = part<Parameters<typeof PillLayerType>[0]>(() => import('./PillLayer').then((m) => m.PillLayer))

/** The box on screen of each draft: what follows a send goes out from it, also when the send began in an earlier view. */
const boxes = new Map<string, (now?: boolean) => Promise<void>>()
/** Sends what the box of `draft` holds, as a press of Send does. For a voice call (features/voice). */
export const sendBox = async (draft: string) => boxes.get(draft)?.(true)

// What stands around the words, apart: a key draws the words again and nothing else (dev/draws.ts).

const Attach = memo(({ onClick }: { onClick(): void }) => <IconButton icon={Plus} label="Attach files" className="rounded-tool! phone:size-11" onClick={onClick} />)

const End = memo(function End({ draft, session, onStop, sends, why, busy, blocked, onSend }: Pick<ComposerProps, 'draft' | 'session' | 'onStop' | 'why' | 'busy' | 'blocked'> & { sends: boolean; onSend(): void }) {
  // On a phone an empty box offers a call, and one with words in it Send, in the same place.
  const phone = usePhone()
  return (
  <Tools>
    {/* Named here, not by a slot: its code then comes with the box and is no part of the first load. */}
    <Microphone field={draft} />
    {!(phone && sends) && <Slot name="composer.tools" draft={draft} session={session} />}
    {onStop && <StopButton onClick={onStop} />}
    {/* Always there, and off with nothing to send. While a turn runs an empty box has Stop in its place. */}
    {(sends || !(onStop || phone)) && <SendButton label={why ?? (busy ? `Send. ${keysLabel('Mod+Enter')} sends it after this turn` : 'Send')} shortcut={!why} disabled={blocked || !sends} onClick={onSend} />}
  </Tools>
  )
})

/** With nothing to choose the box is all there is, but for drafts that were put aside. */
const Under = memo(function Under({ draft, where, rest, children, open, onOpenChange }: Pick<ComposerProps, 'draft' | 'where' | 'rest' | 'children'> & { open: boolean; onOpenChange(open: boolean): void }) {
  const phone = usePhone()
  const drafts = <Stash draft={draft} open={open} onOpenChange={onOpenChange} />
  return (
    <Tray where={where} rest={phone && <>{rest}{drafts}</>} className={!where && !children ? 'hidden has-[button]:flex' : undefined}>
      {children}
      {!phone && drafts}
    </Tray>
  )
})

/**
 * The message box, and the tray under it. Enter sends, Shift+Enter starts a new line. It is one line until the text
 * wraps: then the text takes the whole width with the buttons under it, until the box is empty again. (Going back as
 * soon as the text fits would jump: beside the buttons it wraps sooner than over them.)
 */
export function Composer({ draft, session, placeholder, brief, busy, blocked, why: given, quiet, onBlocked, nexus, cloud, projectFiles, note, tall = false, where, rest, children, history, suggestion, onSend, onStop, onEmptyEnter }: ComposerProps) {
  const field = useRef<HTMLTextAreaElement>(null)
  const picker = useRef<HTMLInputElement>(null)
  const listId = useId()
  /** The reason, read out after a press that sent nothing. */
  const [heard, setHeard] = useState('')
  const [text, setText] = useState(() => readDraft(draft))
  const [word, setWord] = useState<Word>()
  const [active, setActive] = useState(0)
  const [dragging, setDragging] = useState(false)
  const [stashOpen, setStashOpen] = useState(false)
  const recalled = useRef<Recall>({ at: -1, own: '' })
  // A send that waits for a server (files upload, a session starts) holds the next one until it is through.
  const holding = useSending((all) => !!all[draft]?.next)
  useEffect(() => () => letGo(draft), [draft])
  const files = useFiles(draft)
  const stop = cloud ? cloudStop(files) : undefined
  const why = stop ?? given
  const invite = useInvite(draft)
  const found = useSuggestions(word, session, nexus, projectFiles)
  // Comments on diff lines (the Changes tool) go with the message, also with nothing typed.
  const comments = useCommentCount(draft)
  // Passages of answers that the person replied to go with it too.
  const replies = useReplies((all) => all[draft])
  const empty = !text.trim() && files.length === 0 && comments === 0 && !replies?.length
  const phone = usePhone()
  // A phone has no Tab to take it with.
  const offered = !text && !phone && suggestion
  const stops = !!busy && !!onStop

  // Referenced artifacts are chips; the box holds the person's own words.
  const split = splitRefs(text)
  // Sessions, files and folders named in the words are pills. What the box typed keeps its pills; words that came from
  // elsewhere (a draft, a queued message, the history) are read again.
  const [marked, setMarked] = useState<Marked>(() => ({ body: '', shown: '', pills: [] }))
  const [edit, setEdit] = useState(() => pillsModule)
  const mentions = word?.kind === '@' || MAY_MENTION.test(split.body)
  useEffect(() => {
    if (mentions && !edit) void loadPills().then(setEdit, () => {})
  }, [mentions, edit])
  const view = useMemo<Marked>(() => (marked.body === split.body ? marked : { body: split.body, ...(edit?.pillsOf(split.body) ?? { shown: split.body, pills: [] }) }), [marked, split.body, edit])
  const edits = useRef<Pills>({ shown: '', pills: [], gone: [] })
  /** The box's pills now, with what its last edit took. */
  const pillState = () => Object.assign(edits.current, { shown: view.shown, pills: view.pills })
  const unrefer = (gone: Ref) => {
    change(joinRefs({ ...split, refs: split.refs.filter((one) => one !== gone) }))
    // Its source file goes with it.
    for (const file of filesOf(draft)) if (file.name.includes(`(${gone.id}).`)) removeFile(draft, file.id)
  }

  const [wrapped, setWrapped] = useState(false)
  // A phone has no room for the words beside its buttons.
  const stacked = tall || wrapped || phone
  useLayoutEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- measured before the first paint of what was typed
    if (!split.body) setWrapped(false)
    else if (field.current!.offsetHeight > ONE_LINE) setWrapped(true)
  }, [split.body])

  /** `typed`: the box's own words and caret, after a key. A word that a pill begins with is no word to complete. */
  const change = (next: string, typed?: { shown: string; caret: number; pills: readonly Pill[] }) => {
    setText(next)
    keepDraft(draft, next)
    const at = typed && wordAt(typed.shown, typed.caret)
    setWord(at && !typed.pills.some((pill) => pill.at === at.from) ? at : undefined)
    setActive(0)
  }

  /** The box now says `shown`, with `pills`: the message follows. */
  const mark = (shown: string, pills: Pill[], caret?: number) => {
    const body = edit && pills.length ? edit.rawOf(shown, pills) : shown
    setMarked({ body, shown, pills })
    change(joinRefs({ ...split, body }), caret === undefined ? undefined : { shown, caret, pills })
  }

  /** What the person typed, pasted, cut or undid in the box. */
  const typed = (shown: string, caret: number) => {
    mark(shown, edit ? edit.edited(pillState(), shown) : [], caret)
  }

  // Before the next key can come: a box that goes over to another draft still holds the text of the one before, and a
  // letter typed then would write that text over the other draft.
  useLayoutEffect(() => {
    // A kept view comes back: the draft may have changed meanwhile, and usually has not.
    // eslint-disable-next-line react-hooks/set-state-in-effect -- before the next key
    setText(readDraft(draft))
    return onDraft(draft, (next, here) => {
      setText(next)
      if (here) field.current!.focus()
    })
  }, [draft])
  useEffect(() => {
    const input = field.current!
    // A session that started has another id now, and this is still its box: the cursor stays among the words.
    if (input === document.activeElement && input.value === boxWords(splitRefs(readDraft(draft)).body)) return
    // A field the person is already in keeps the focus: a rename from the sidebar opens the session under it.
    // Unless this box was asked for, as a side chat that just opened asks.
    // The field of a view that just went into hiding is left too, though the browser takes the cursor out of it later.
    // An open menu keeps it as well: its rows beside it would close under the person's hand while the page still loads.
    if (cursorWanted(draft) || !document.activeElement?.matches(':is(input, textarea, [contenteditable="true"]):not([inert] *), [role="menu"][data-state="open"], [role="menu"][data-state="open"] *')) input.focus()
    input.setSelectionRange(input.value.length, input.value.length)
  }, [draft])

  const add = useCallback((given: Iterable<File>) => void (nexus ? notify(NEXUS_NO_FILES, { tone: 'error' }) : addFiles(draft, given)), [draft, nexus])

  // Files can be dropped anywhere on the window. A part with a composer of its own (`data-drop-zone`, such as a side
  // chat) takes what is dropped on it, and the main composer takes the rest.
  useEffect(() => {
    let depth = 0
    const has = (e: DragEvent) => e.dataTransfer?.types.includes('Files')
    const zoneOf = (node: EventTarget | null) => (node instanceof Element ? node.closest('[data-drop-zone]') : null)
    const mine = (e: DragEvent) => zoneOf(e.target) === zoneOf(field.current)
    const enter = (e: DragEvent) => has(e) && (depth++, setDragging(mine(e)))
    const leave = (e: DragEvent) => has(e) && --depth <= 0 && setDragging(false)
    const over = (e: DragEvent) => has(e) && (e.preventDefault(), setDragging(mine(e)))
    const drop = (e: DragEvent) => {
      if (!has(e)) return
      e.preventDefault()
      depth = 0
      if (!mine(e)) return setDragging(false)
      setDragging(false)
      add(e.dataTransfer!.files)
    }
    const all = { dragenter: enter, dragleave: leave, dragover: over, drop }
    for (const [name, listener] of Object.entries(all)) window.addEventListener(name, listener as EventListener)
    return () => {
      for (const [name, listener] of Object.entries(all)) window.removeEventListener(name, listener as EventListener)
    }
  }, [draft, add])

  async function send(now = !!busy) {
    if (quiet && why && (blocked || stop)) {
      // Emptied first, so that a second press is read out too.
      setHeard('')
      requestAnimationFrame(() => setHeard(why))
      // And gone again: it is not on the page twice.
      setTimeout(() => setHeard(''), 1500)
      return onBlocked?.()
    }
    if (stop) return
    if (blocked) return onBlocked?.()
    // Send is never ignored: what is pressed while the one before is on its way follows it.
    if (follows(draft, now)) return
    const raw = readDraft(draft)
    const [comments, quoted] = [commentsOf(draft), repliesOf(draft)]
    if (!raw.trim() && !filesOf(draft).length && !comments.length && !quoted.length) return
    if (nexus && needsWords(raw)) return void notify('Add some words after the command.')
    setWord(undefined)
    recalled.current = { at: -1, own: '' }
    const same = samePerson()
    const sent = onSend(withQuotes(quoted, promptText(comments, raw.trim())), now)
    // Only what went goes from the box. What came meanwhile stays.
    const done = () => {
      takeSent(draft, raw)
      dropReplies(draft, quoted)
      removeComments(draft, comments.map(({ id }) => id))
    }
    // The usual send is at once. A start waits for the server, and keeps the text if it fails.
    if (!(sent instanceof Promise)) return void (sent !== false && done())
    let ok = false
    // A send that throws without having said why is said here: a press is never lost without a word.
    const through = sent.then((it) => void (ok = it !== false), failed("Couldn't send"))
    const next = await sending(draft, through.then(() => void (ok && same() && done())))
    if (ok && next && (readDraft(draft).trim() || filesOf(draft).length)) await boxes.get(draft)?.(next.now)
  }
  const latest = useRef(send)
  const pressed = useCallback(() => void latest.current(), [])
  const attach = useCallback(() => picker.current?.click(), [])
  useEffect(() => {
    latest.current = send
    boxes.set(draft, send)
    return () => void (boxes.get(draft) === send && boxes.delete(draft))
  })

  /** `inside`: Tab on a folder goes on to what is in it. */
  function pick(item: Suggestion, inside = false) {
    if (!word) return
    // A session, file or folder picked is a pill. A folder gone into is words still: its path is being typed.
    const pill = inside ? undefined : edit?.pillFor(item.insert, word.from)
    const done = complete(view.shown, word, pill?.shown ?? item.insert, !inside)
    edits.current.gone = []
    mark(done.text, edit ? edit.byPlace([...edit.kept(view.shown, done.text, view.pills), ...(pill ? [pill] : [])]) : [], inside ? done.caret : undefined)
    // Letters typed since then stay where they went.
    requestAnimationFrame(() => field.current?.value === done.text && field.current.setSelectionRange(done.caret, done.caret))
  }

  function press(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.nativeEvent.isComposing) return
    const input = e.currentTarget
    if (word) {
      const count = found.items.length
      if (e.key === 'Escape') return void (e.preventDefault(), e.stopPropagation(), setWord(undefined))
      if (count && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) return void (e.preventDefault(), setActive((active + (e.key === 'ArrowDown' ? 1 : count - 1)) % count))
      if (count && (e.key === 'Enter' || e.key === 'Tab') && !e.shiftKey) {
        const item = found.items[Math.min(active, count - 1)]!
        // A command typed in full sends on Enter.
        if (!(e.key === 'Enter' && item.insert === text.trim())) return void (e.preventDefault(), pick(item, e.key === 'Tab' && item.group === 'Folders' && item.label.toLowerCase() !== word.query.toLowerCase()))
      }
    }
    // Mod+S parks the draft; in an empty box it brings the only one back, or shows them all.
    if (e.code === 'KeyS' && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
      e.preventDefault()
      const drafts = stashed()
      if (text.trim()) return void (stash(text), change(''))
      if (drafts.length === 1) return restoreStashed(draft, drafts[0]!.id)
      return setStashOpen(drafts.length > 0)
    }
    if (e.key === 'Tab' && !e.shiftKey && offered) return void (e.preventDefault(), change(offered))
    // Shift+Tab before the first letter goes to the next permission mode, as in the agents' own terminals.
    const modes = commands.get('model.next-mode')
    if (e.key === 'Tab' && e.shiftKey && input.selectionEnd === 0 && !input.closest('[data-drop-zone]') && modes?.when?.()) return void (e.preventDefault(), modes.run())
    const plain = !e.shiftKey && !e.metaKey && !e.ctrlKey && !e.altKey
    if (history && plain && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      const back = e.key === 'ArrowUp'
      const inHistory = recalled.current.at >= 0
      const atEdge = back ? input.selectionStart === 0 && input.selectionEnd === 0 : inHistory && input.selectionStart === input.value.length
      if ((inHistory && atEdge) || (back && (atEdge || !split.body))) {
        const next = recall(history(), recalled.current, text, back)
        if (next) {
          e.preventDefault()
          recalled.current = next.recall
          change(next.text)
          // Up leaves the caret at the start, Down at the end, so the next press goes on.
          requestAnimationFrame(() => field.current?.setSelectionRange(back ? 0 : next.text.length, back ? 0 : next.text.length))
          return
        }
      }
    }
    if (e.key !== 'Enter' || e.shiftKey) return
    // A key that is still down from the message before it asks for nothing more, and never stops the agent.
    if (empty && e.repeat) return void e.preventDefault()
    if (empty && onEmptyEnter?.(e.metaKey || e.ctrlKey)) return void e.preventDefault()
    // Mod+Enter in an empty field is a shortcut of the session (features/session/register.ts).
    if (empty && (e.metaKey || e.ctrlKey)) return
    e.preventDefault()
    void send(!!busy && !(e.metaKey || e.ctrlKey))
  }

  function paste(e: ClipboardEvent) {
    const { files: given } = e.clipboardData
    if (given.length) {
      e.preventDefault()
      return add(given)
    }
    const words = e.clipboardData.getData('text/plain')
    if (words.length <= LONG_PASTE || nexus) return void edit?.pasteMentions(e.nativeEvent, field.current!, pillState())
    e.preventDefault()
    void addFiles(draft, [new File([words], 'pasted-text.txt', { type: 'text/plain' })])
  }

  const status = why && !empty && !quiet ? why : (note ?? (holding ? (files.length ? 'Your message is sent when the earlier files have finished uploading.' : 'Your message is sent after the one before it.') : undefined))
  return (
    <div data-bottom-bar className="@container flex min-w-0 flex-col">
      <Shell>
      <Box onClick={({ currentTarget, target }) => currentTarget.contains(target as Node) && field.current?.focus()}>
        {word && (
          <Suspense>
            <Suggestions id={listId} items={found.items} active={Math.min(active, found.items.length - 1)} loading={found.loading} error={found.error} note={found.note} onPick={(item) => pick(item)} onPoint={setActive} />
          </Suspense>
        )}
        {dragging && <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center rounded-shell bg-cover text-sm font-medium text-foreground ring-2 ring-grip ring-inset">{nexus ? 'Nexus takes text only' : 'Drop files to attach them'}</div>}
        {!!replies?.length && <Replies draft={draft} replies={replies} />}
        {split.refs.length > 0 && (
          <div className="px-3 pt-2">
            <Refs refs={split.refs} remove={unrefer} />
          </div>
        )}
        <Suspense>{files.length > 0 && <Chips draft={draft} files={files} cloud={cloud} />}</Suspense>
        <div className="grid grid-cols-[auto_minmax(0,1fr)_auto] items-end gap-x-1 px-1.5 pt-1">
          <div className={cn('relative row-start-1 min-w-0', stacked ? 'col-span-full' : 'col-start-2 mb-1')}>
          {/* While it is drawn, the box's own letters are clear and its pills show through. */}
          {view.pills.length > 0 && (
            <Suspense fallback={null}>
              <PillLayer field={field} shown={view.shown} pills={view.pills} className={cn('py-2 text-box', PHONE_FIELD, stacked ? 'px-2.5' : 'px-1.5')} />
            </Suspense>
          )}
          <TextBox
            data-composer
            ref={field}
            rows={1}
            value={view.shown}
            placeholder={invite ?? (offered ? `${offered}  ·  Tab` : (phone && brief) || placeholder)}
            aria-label={placeholder}
            aria-description={quiet ? why : undefined}
            aria-autocomplete="list"
            aria-controls={word ? listId : undefined}
            aria-activedescendant={word && found.items.length ? `${listId}-${active}` : undefined}
            onChange={(e) => {
              recalled.current = { at: -1, own: '' }
              typed(e.target.value, e.target.selectionStart)
            }}
            onBlur={() => setWord(undefined)}
            onKeyDown={press}
            onPaste={paste}
            className={cn('selectable block field-sizing-content max-h-[clamp(38px,25vh,240px)] phone:max-h-[calc(var(--seen-height,100dvh)*0.3)] w-full resize-none bg-transparent py-2 text-box text-foreground outline-none placeholder:text-faint focus-visible:shadow-none focus-visible:outline-none', PHONE_FIELD, stacked ? 'px-2.5' : 'px-1.5', tall && 'min-h-[calc(2lh+16px)]', invite === 'Speak now' && 'placeholder:text-foreground', '[[data-pills]~&]:text-transparent [[data-pills]~&]:caret-foreground [[data-pills]~&]:selection:text-foreground')}
          />
          </div>
          <div className={cn('col-start-1 flex pb-2 pl-0.5 phone:-ml-1.5 phone:pb-1.5', stacked ? 'row-start-2' : 'row-start-1')}>
            {!nexus && (
              <>
                <input ref={picker} type="file" multiple hidden onChange={(e) => (void addFiles(draft, [...(e.target.files ?? [])]), (e.target.value = ''))} />
                <Attach onClick={attach} />
              </>
            )}
          </div>
          <div className={cn('col-start-3 pb-1.5', stacked ? 'row-start-2' : 'row-start-1')}>
            <End draft={draft} session={session} onStop={stops ? onStop : undefined} sends={!empty} why={why} busy={busy} blocked={blocked || !!stop} onSend={pressed} />
          </div>
        </div>
        {quiet && <span role="status" className="sr-only">{why && heard}</span>}
        {status && (
          <div role="status" className="px-3.5 pb-2 text-xs text-muted-foreground">
            {status}
          </div>
        )}
      </Box>
      <Under draft={draft} where={where} rest={rest} open={stashOpen} onOpenChange={setStashOpen}>
        {children}
      </Under>
      </Shell>
    </div>
  )
}
