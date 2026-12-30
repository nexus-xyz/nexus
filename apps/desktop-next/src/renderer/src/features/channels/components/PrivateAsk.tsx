import { useEffect, useLayoutEffect, useRef } from 'react'
import { ArrowUp, Copy, Square, X } from 'lucide-react'
import type { BoardInfo, BoardMessage } from '@shared/rest/board'
import { samePerson } from '@/models/scope'
import { notify } from '@/models/notices'
import { Button, Icon, IconButton, Spinner, Splitter, Textarea } from '@/ui'
import { Markdown } from '@/ui/Markdown'
import { useThread, rootsOf, useThreads } from '../board'
import { ask, change, EMPTY, MAX_QUESTION, stop, useTalks, wire } from '../private'
import { destination, setDraft, useDrafts, useMentions } from '../send'
import { THREAD, useThreadWidth } from '../width'

const SUGGESTIONS = [
  ['Summarize', 'Summarize the discussion and list any unanswered questions.'],
  ['Draft a reply', 'Draft a short reply to the latest question. Return just the reply.'],
] as const

/** Nexus beside a channel or a thread. Only this person sees it. */
export function PrivateAsk({ info, channel, thread, close }: { info: BoardInfo; channel: string; thread?: string; close(): void }) {
  const at = destination(channel, thread)
  const talk = useTalks((all) => all[at]) ?? EMPTY
  const roots = rootsOf(useThreads(channel).data)
  const replies = useThread(thread).data
  const [width, setWidth] = useThreadWidth()
  const box = useRef<HTMLTextAreaElement>(null)
  useEffect(() => box.current?.focus(), [at])
  const log = useRef<HTMLDivElement>(null)
  const follow = useRef(true)
  useLayoutEffect(() => {
    const box = log.current
    if (box && follow.current) box.scrollTop = box.scrollHeight
  }, [talk.turns, talk.busy])
  const messages: BoardMessage[] = thread ? (replies ? [replies.message, ...replies.replies] : []) : (roots ?? []).map((one) => one.message)
  const person = (actor: string) => info.people.find((one) => one.actor === actor)
  const loading = thread ? !replies : !roots
  const long = [...talk.draft].length > MAX_QUESTION
  const send = () => {
    if (loading || !talk.draft.trim() || long) return
    follow.current = true
    const question = talk.draft.trim()
    const message = wire(question, messages, (one) => one.author?.name || person(one.actor)?.name || 'Workspace member', (actor) => person(actor)?.handle)
    void ask(at, question, message)
  }
  const draft = useDrafts((drafts) => drafts[at] ?? '')
  const insert = (answer: string, replace = false) => {
    const mentions = useMentions.getState()[at] ?? []
    const previous = useDrafts.getState()[at] ?? ''
    if (replace && draft !== previous) return notify('Your draft changed. Review it before replacing it.')
    const next = previous && !replace ? `${previous}\n\n${answer}` : answer
    if (next.length > 10_000) return notify('This would exceed the 10,000 character limit.')
    const current = samePerson()
    setDraft(at, next, undefined, replace ? [] : mentions)
    notify(replace ? 'Draft replaced' : 'Added to draft', {
      action: { label: 'Undo', run: () => {
        if (!current()) return
        if (useDrafts.getState()[at] !== next) return notify('Your draft has changed since then.')
        setDraft(at, previous, undefined, mentions)
      } },
    })
    close()
    const label = thread ? 'textarea[aria-label="Reply"]' : 'textarea[aria-label^="Message "]'
    requestAnimationFrame(() => document.querySelector<HTMLTextAreaElement>(label)?.focus())
  }
  return (
    <aside aria-label="Ask Nexus privately" style={{ '--thread': `${width}px` } as React.CSSProperties} className="animate-arrive absolute inset-0 z-10 flex flex-col border-l border-border bg-cover @3xl:relative @3xl:bg-transparent @3xl:w-(--thread) @3xl:shrink-0">
      <Splitter side="right" value={width} min={THREAD.min} max={THREAD.max} onChange={setWidth} onReset={() => setWidth(THREAD.usual)} className="absolute inset-y-0 -left-0.5 z-10 hidden @3xl:block" />
      <div className="flex h-10 shrink-0 items-center gap-2 border-b border-border pr-2 pl-4">
        <h2 className="min-w-0 flex-1 truncate text-sm font-semibold">
          Nexus <span className="font-normal text-muted-foreground">· {thread ? 'this thread' : `#${channel}`}</span>
        </h2>
        <IconButton icon={X} label="Close Nexus" size="sm" onClick={close} />
      </div>
      <div
        ref={log}
        onScroll={({ currentTarget: box }) => {
          follow.current = box.scrollHeight - box.scrollTop - box.clientHeight < 2
        }}
        role="log"
        aria-label="Private answers"
        className="scroll-y flex min-h-0 flex-1 flex-col gap-4 px-4 py-3"
      >
        {talk.turns.length === 0 && (
          <div className="flex flex-col items-start gap-1.5">
            <p className="text-sm text-muted-foreground">Ask about the recent messages here.</p>
            {SUGGESTIONS.map(([name, text]) => (
              <Button key={name} size="sm" onClick={() => (change(at, { draft: text }), box.current?.focus())}>
                {name}
              </Button>
            ))}
          </div>
        )}
        {talk.turns.map((turn, index) => (
          <div key={index} className="flex flex-col gap-2">
            <p className="selectable max-w-[85%] self-end rounded-md bg-bubble px-3.5 py-2 text-base whitespace-pre-wrap">{turn.question}</p>
            {turn.answer !== undefined && (
              <>
                <div className="flex gap-2 text-xs text-faint">
                  <span className="font-semibold text-foreground">Nexus</span>
                  {turn.model}
                </div>
                <Markdown text={turn.answer} />
                <div className="flex flex-wrap gap-1">
                  <Button size="sm" variant="primary" onClick={() => insert(turn.answer!)}>
                    Add to message box
                  </Button>
                  {draft && <Button size="sm" onClick={() => insert(turn.answer!, true)}>Replace draft</Button>}
                  <Button size="sm" variant="ghost" icon={Copy} onClick={() => void navigator.clipboard.writeText(turn.answer!).then(() => notify('Copied'))}>
                    Copy
                  </Button>
                </div>
              </>
            )}
            {turn.failed && (
              <p role="alert" className="text-sm text-destructive">
                {turn.failed}
              </p>
            )}
          </div>
        ))}
        {talk.busy && (
          <p role="status" className="flex items-center gap-2 text-sm text-muted-foreground">
            <Spinner size={14} /> Thinking…
          </p>
        )}
      </div>
      <form
        className="transition-state mx-3 mb-2 flex shrink-0 flex-col gap-1 rounded-lg bg-composer p-2 shadow-composer ring-1 ring-ring-composer focus-within:ring-ring-composer-focus"
        onSubmit={(e) => {
          e.preventDefault()
          send()
        }}
      >
        <Textarea
          ref={box}
          rows={2}
          aria-label="Ask Nexus privately"
          placeholder={thread ? 'Ask Nexus about this thread' : `Ask Nexus about #${channel}`}
          className="border-0 bg-transparent px-1.5! shadow-none! ring-0!"
          value={talk.draft}
          onChange={(e) => change(at, { draft: e.target.value })}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault()
              send()
            }
          }}
        />
        <div className="flex items-center gap-2 pl-1">
          <span className={long ? 'text-xs text-destructive' : 'text-xs text-faint'}>{long ? 'Limit your question to 6,000 characters.' : 'Only visible to you'}</span>
          <span className="flex-1" />
          {talk.busy ? (
            <IconButton icon={Square} label="Stop Nexus" size="sm" onClick={() => stop(at)} />
          ) : (
            <button type="submit" aria-label="Ask Nexus" disabled={loading || !talk.draft.trim() || long} className="transition-state press flex size-7 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground hover:opacity-88 active:opacity-72 disabled:opacity-40">
              <Icon icon={ArrowUp} />
            </button>
          )}
        </div>
      </form>
      <p className="shrink-0 px-4 pb-2 text-xs text-faint">Nothing posts until you send it.</p>
    </aside>
  )
}
