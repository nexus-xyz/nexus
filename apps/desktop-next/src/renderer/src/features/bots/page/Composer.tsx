import { type KeyboardEvent, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Pencil, X } from 'lucide-react'
import type { Bot, Run } from '@shared/rest/bots'
import { Box, PHONE_FIELD, SendButton, Shell, Stash, StopButton, Tools, Tray } from '@/features/composer'
import { Dictate, useInvite } from '@/features/dictation'
import { LANE } from '@/features/session'
import { useAccess } from '@/models/access'
import { addToDraft, keepDraft, onDraft, onFocusDraft, readDraft, restoreStashed, stash, stashed, takeSent } from '@/models/drafts'
import { usePhone } from '@/models/settings'
import { call } from '@/services/platform'
import { plainError } from '@/lib/errorWords'
import { cn } from '@/lib/cn'
import { Collapse, IconButton, StatusMark, TextBox } from '@/ui'
import { answeredWith, keep, useAdmin } from '../api'
import { canChange } from '../rules/bots'
import { asksForJob, isJob } from '../rules/hello'
import { badMessage, holdLine, live, refuses, sentOf } from '../rules/runs'
import { canStop, queueOf } from '../rules/turns'
import { BotModel, BotPays } from './BotChips'
import { sendTo, type Steps, skipEvents, stopRun, takeBack, useSkipping, useStopping, useTakingBack } from './chatRuns'
import { useModelMarks } from './marks'
import { SourceIcon } from './Turns'
import { changeBot, useGauge, usePays } from './pay'

/** The bot's message box. A message is words only: Gateway takes nothing else for a bot. */
export function Composer({ bot, chat, runs, queued, steps }: { bot: Bot; chat: string | undefined; runs: readonly Run[]; queued: readonly Run[]; steps: Steps }) {
  const draft = `bot:${bot.id}`
  const field = useRef<HTMLTextAreaElement>(null)
  const [text, setText] = useState(() => readDraft(draft))
  const invite = useInvite(draft)
  const [sending, setSending] = useState(false)
  const [problem, setProblem] = useState<string>()
  const [drafts, setDrafts] = useState(false)
  /** Which of the sent messages is in the box, from the newest, and what was typed before. */
  const recalled = useRef({ at: -1, own: '' })
  const admin = useAdmin()
  const { features } = useAccess()
  const gauge = useGauge((s) => s.open)
  const budget = usePays(bot)?.budget
  const mine = canChange(bot, admin)
  const no = refuses(bot)
  const working = runs.find(({ status }) => status === 'running')
  // Before its agent started there is no turn to stop.
  const log = working && steps.get(working.id)?.log
  const stops = !!working && (working.turn ? canStop(working.turn) || working.turn.state === 'stopping' : log?.kind === 'read' && log.events.length > 0)
  const stopping = useStopping((s) => !!working && !!s[working.id]) || working?.turn?.state === 'stopping'
  const stop = stops && mine ? () => void stopRun(bot.id, working) : undefined
  const waits = runs[0]?.status === 'needs_decision'

  // Before the next key can come, and with what was written since the first draw.
  useLayoutEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect -- before the next key
    setText(readDraft(draft))
    // Back on this page, they go on after what is there. The browser puts the cursor before it.
    field.current!.setSelectionRange(field.current!.value.length, field.current!.value.length)
    return onDraft(draft, (next, here) => {
      setText(next)
      if (here) field.current?.focus()
    })
  }, [draft])
  useEffect(() => () => useGauge.setState({ open: false }), [])
  useEffect(() => onFocusDraft(draft, () => field.current?.focus()), [draft])

  const change = (next: string) => {
    setText(next)
    setProblem(undefined)
    keepDraft(draft, next)
  }
  const send = async () => {
    if (sending || !chat || no) return
    const why = badMessage(text)
    if (why) return void (text.trim() && setProblem(why))
    setSending(true)
    setProblem(undefined)
    recalled.current = { at: -1, own: '' }
    try {
      // The answer to the bot's own question is what it does from now on. It is saved first, so that the first run has it.
      // A bot that sets itself up proposes it in its own answer.
      if (!features.botSetup && mine && asksForJob(bot) && isJob(text)) {
        keep(await call('bots.change', { bot: bot.id, change: { job: text.trim() } }))
      }
      await sendTo(bot.id, chat, text.trim())
      takeSent(draft, readDraft(draft).startsWith(text) ? text : '')
    } catch (error) {
      // Its words stay in the box. With no answer it may have arrived, and the same words again are the same message.
      setProblem(answeredWith(error) ? plainError(error instanceof Error ? error.message : String(error)).words : "No reply from Nexus yet, so your message may have been sent. You can safely send it again: it won't arrive twice.")
    }
    setSending(false)
  }
  const press = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return
    const box = event.currentTarget
    if (event.key === 'Escape') {
      if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return
      if (box.value || !stop || stopping) return
      event.preventDefault()
      stop()
      return
    }
    // The saved drafts are those of the sessions too: one list, the same key.
    if ((event.metaKey || event.ctrlKey) && !event.shiftKey && !event.altKey && event.code === 'KeyS') {
      event.preventDefault()
      const all = stashed()
      if (text.trim()) return void (stash(text), change(''))
      if (all.length === 1) return restoreStashed(draft, all[0]!.id)
      return setDrafts(all.length > 0)
    }
    if (event.key === 'Enter' && !event.shiftKey) return void (event.preventDefault(), void send())
    if ((event.key !== 'ArrowUp' && event.key !== 'ArrowDown') || event.shiftKey || event.metaKey || event.ctrlKey || event.altKey) return
    const back = event.key === 'ArrowUp'
    const { at, own } = recalled.current
    if (back ? box.selectionStart !== 0 || box.selectionEnd !== 0 : at < 0 || box.selectionStart !== box.value.length) return
    const sent = sentOf(runs)
    const next = at + (back ? 1 : -1)
    if (next >= sent.length) return
    event.preventDefault()
    recalled.current = { at: next, own: at < 0 ? text : own }
    const words = next < 0 ? own : sent.at(-1 - next)!
    change(words)
    requestAnimationFrame(() => box.setSelectionRange(back ? 0 : words.length, back ? 0 : words.length))
  }
  const hold = holdLine(bot)
  const phone = usePhone()
  const saved = !no && <Stash draft={draft} open={drafts} onOpenChange={setDrafts} />
  return (
    <div data-bottom-bar className={`${LANE} @container flex shrink-0 flex-col pt-1 pb-(--page-foot,16px)`}>
      <Collapse open={queued.length > 0}>
        <div className="mx-3 rounded-t-md bg-well px-2 pt-1.5 pb-1">
          {hold && <p className="px-1.5 py-1 text-sm text-foreground">{hold}</p>}
          <ul aria-label="Queued" className="scroll-y max-h-36">
            {queueOf(queued).map((one) =>
              one.kind === 'run' ? <Queued key={one.run.id} bot={bot} run={one.run} edit={(words) => addToDraft(draft, words)} mine={mine} /> : <QueuedEvents key={one.run.id} bot={bot} run={one.run.id} source={one.source} title={one.title} mine={mine} />,
            )}
          </ul>
        </div>
      </Collapse>
      <Shell>
      <Box onClick={() => field.current?.focus()}>
        <div className="flex items-end gap-1 px-1.5 pt-1 phone:flex-wrap phone:gap-y-0">
          <TextBox
            ref={field}
            data-composer
            autoFocus
            rows={1}
            value={text}
            disabled={!!no}
            placeholder={no ?? invite ?? `Message ${bot.name}`}
            aria-label={`Message ${bot.name}`}
            onChange={(event) => {
              recalled.current = { at: -1, own: '' }
              change(event.target.value)
            }}
            onKeyDown={press}
            className={cn('selectable mb-1 field-sizing-content max-h-[clamp(38px,25vh,240px)] phone:max-h-[calc(var(--seen-height,100dvh)*0.3)] min-w-0 flex-1 resize-none bg-transparent px-2.5 py-2 text-base leading-normal text-foreground outline-none placeholder:text-faint focus-visible:shadow-none focus-visible:outline-none', PHONE_FIELD, 'phone:mb-0 phone:basis-full', invite === 'Speak now' && 'placeholder:text-foreground')}
          />
          <Tools className="mb-1.5 phone:ml-auto">
            <Dictate field={draft} disabled={!!no} />
            {stop && <StopButton disabled={stopping} onClick={stop} />}
            {(text.trim() || !stop) && <SendButton label={runs.some(live) ? 'Queue' : 'Send'} disabled={sending || !chat || !!no || !text.trim()} onClick={() => void send()} />}
          </Tools>
        </div>
        {problem && (
          <p role="alert" className="px-3.5 pb-2 text-xs text-destructive">
            {problem}
          </p>
        )}
      </Box>
      <Tray
        rest={phone && saved}
        where={
          waits && (
            <span className="flex items-center gap-1.5 px-1.5 text-sm text-foreground">
              <StatusMark mark="you" /> Waiting for you
            </span>
          )
        }
      >
          {mine && (
            <>
              <BotModel
                bot={bot}
                words="The bot's model. A change applies from the next run."
                onPick={(picked, offered) =>
                  void changeBot(bot, picked, budget).then((ok) => {
                    const newest = runs.find(({ status }) => status !== 'cancelled')
                    if (!ok || !newest) return
                    const now = { model: bot.model, effort: bot.effort, ...picked }
                    const name = (all: { value: string; name: string }[] | undefined, value: string | null | undefined) => value && (all?.find((one) => one.value === value)?.name ?? value)
                    const words = [name(offered?.model, now.model) || name(offered?.agent, picked.agent) || 'the default model', name(offered?.effort, now.effort)].filter(Boolean).join(' · ')
                    useModelMarks.setState({ [bot.id]: { after: newest.id, words } })
                  })
                }
              />
              <BotPays bot={bot} title="Billing" open={gauge} onOpenChange={(open) => useGauge.setState({ open })} onPick={(pays) => void changeBot(bot, { pays }, budget)} />
            </>
          )}
          {!phone && saved}
      </Tray>
      </Shell>
    </div>
  )
}

/** A message that waits behind the run at work. Gateway starts them in order, so it has no grip and no "Send now". */
function Queued({ bot, run, edit, mine }: { bot: Bot; run: Run; edit(words: string): void; mine: boolean }) {
  const busy = useTakingBack((s) => !!s.runs[run.id])
  const cannot = useTakingBack((s) => s.cannot)
  const words = run.message
  return (
    <li className={cn('group/queued flex min-h-8 items-center gap-2 px-1.5 text-sm', busy && 'opacity-50')}>
      <span title={words} className="min-w-0 flex-1 truncate text-secondary">
        {words ?? 'Triggered run'}
      </span>
      {mine && !cannot && (
        <span className="flex gap-0.5">
          {words && <IconButton icon={Pencil} label="Edit" size="sm" disabled={busy} onClick={() => void takeBack(bot, run).then((back) => back && edit(words))} />}
          <IconButton icon={X} label="Cancel message" size="sm" disabled={busy} onClick={() => void takeBack(bot, run)} />
        </span>
      )}
    </li>
  )
}

/** What a trigger sent while the bot worked. The person did not write it: they can only skip it. */
function QueuedEvents({ bot, run, source, title, mine }: { bot: Bot; run: string; source: string; title: string; mine: boolean }) {
  const busy = useSkipping((s) => !!s[run])
  return (
    <li className={cn('flex min-h-8 items-center gap-2 px-1.5 text-sm', busy && 'opacity-50')}>
      <SourceIcon source={source} />
      <span title={title} className="min-w-0 flex-1 truncate text-secondary">
        {title}
      </span>
      {mine && <IconButton icon={X} label="Skip" size="sm" disabled={busy} onClick={() => void skipEvents(bot.id, run)} />}
    </li>
  )
}
