import { useContext, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { showHidden } from '@shared/links'
import { type Prompt, useSessionRow } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { agentName } from '@/lib/format'
import { serviceOf, toolKind, toolWords } from '@/lib/toolWords'
import { ICONS } from './ToolCall'
import { BoxSide, Button, Chevron, Icon, Menu, MenuContent, MenuItem, MenuTrigger } from '@/ui'
import { useAim } from '@/ui/aim'
import { commandOf, folderOf, isShownRun, lineOf, needsLabel, placeLine } from '../approval'
import { featureOf } from '../prompts'
import { CopyButton } from './Actions'
import { Card, type CardProps, OnPage, Reason, useAnswer, useGuard, useWhole, YesKeys } from './Card'
import { Request, requestText } from './Request'
import { ToolLogo } from './ServiceLogo'

/** What the agent wants to do. Allow comes once the whole of it was in view. */
export function Permission({ session, prompt, more, agent }: CardProps) {
  const { sent, error, answer, sending } = useAnswer(session, prompt.requestId)
  const where = useSessionRow(session)?.where
  const region = useRef<HTMLDivElement>(null)
  const [denying, setDenying] = useState(false)
  const { ask, options } = prompt
  // Without its event the card has one line only, and that line is not the request.
  const needsApp = prompt.kind === 'ui' || featureOf(prompt) !== undefined
  const whole = useWhole(region, ask ? JSON.stringify(ask.input) : '') && !!ask && !needsApp
  const { element, allowing, armed, aimed } = useGuard({ session, request: prompt.requestId, kind: 'permission', whole, allow: () => void answer('allow') })

  const offered = (decision: string) => options.find((option) => option.decision === decision)
  const rules = options.filter(({ decision }) => !['deny', 'allow', 'allowSession'].includes(decision))
  const title = !ask?.tool ? prompt.summary : needsApp ? `${agentName(agent)} needs the Nexus app` : isShownRun(ask.tool) ? `${agentName(agent)} wants to run a command in a terminal you can see` : `${agentName(agent)} wants to ${toolWords(ask.tool).wants}`
  const reason = ask?.description ?? ask?.input.description ?? ask?.input.justification
  const folder = ask && folderOf(ask.input)
  const text = ask && requestText(agent, ask.tool, ask.input)
  const simple = ask && commandOf(agent, ask.tool, ask.input) !== undefined
  const forSession = offered('allowSession')
  // Cards of a page are narrow, and have the buttons of the cards beside them.
  const small = useContext(OnPage) ? 'sm' : undefined

  return (
    <Card
      element={element}
      title={showHidden(title)}
      agent={agent}
      logo={ask && !needsApp && <ToolLogo service={serviceOf(ask.tool, ask.input)} />}
      place={placeLine(where)}
      note={sent ? sending : needsApp ? "This app can't do this. You can only deny it." : undefined}
      error={error}
      more={more}
      footer={
        <>
          {!denying && offered('deny') && !needsApp && (
            <div className={cn('flex flex-wrap', !small && 'mr-auto -ml-2.5 @max-lg/footer:basis-full')}>
              {whole && rules.length > 0 && (
                <Menu>
                  <MenuTrigger asChild>
                    <Button size="sm" variant="ghost" disabled={sent} className="text-muted-foreground">
                      Allow always…
                    </Button>
                  </MenuTrigger>
                  <BoxSide value="bottom">
                    <MenuContent>
                      {rules.map(({ decision, label, rule }) => (
                        // Where it is remembered is the choice, so the server's words for it stay.
                        <MenuItem key={decision} detail={rule ? showHidden(rule) : undefined} onSelect={() => aimed() && void answer(decision)}>
                          {label}
                        </MenuItem>
                      ))}
                    </MenuContent>
                  </BoxSide>
                </Menu>
              )}
              <Button size="sm" variant="ghost" disabled={sent} className="text-muted-foreground" onClick={() => setDenying(true)}>
                {small ? 'Say why…' : 'Deny with a reason…'}
              </Button>
            </div>
          )}
          {/* The reason field has its own Deny. A second one here would send a bare deny and drop the reason. */}
          {offered('deny') && !denying && (
            <Button size={small} disabled={sent} onClick={() => void answer('deny')}>
              Deny
            </Button>
          )}
          {ask && !needsApp && !whole && (
            <Button
              size={small}
              onClick={() => {
                region.current?.scrollBy({ top: region.current.clientHeight - 24 })
                region.current?.focus({ preventScroll: true })
              }}
            >
              Show the rest
            </Button>
          )}
          {whole && forSession && (
            <Button size={small} disabled={sent} onClick={(event) => (event.detail === 1 ? aimed() : armed()) && void answer('allowSession')}>
              {forSession.label}
            </Button>
          )}
          {whole && offered('allow') && (
            <Button size={small} variant="primary" disabled={sent} {...allowing}>
              Allow
              {!small && (
                <span className="contents @max-[400px]/footer:hidden">
                  <YesKeys />
                </span>
              )}
            </Button>
          )}
        </>
      }
    >
      {typeof reason === 'string' && reason && (simple || ask?.description) && <p className="selectable text-sm break-words text-muted-foreground">{showHidden(reason)}</p>}
      {ask ? (
        <div className="relative flex min-h-0 flex-col">
          <Request agent={agent} tool={ask.tool} input={ask.input} region={region} withCopy={!small} />
          {!small && (
            <div className="absolute top-[7px] right-2 rounded-sm bg-well">
              <CopyButton label="Copy the request" text={() => text ?? ''} />
            </div>
          )}
        </div>
      ) : (
        <p className="text-sm text-muted-foreground">This app didn&apos;t receive the full request, so you can&apos;t allow it.</p>
      )}
      {folder && <p className="text-xs break-words text-muted-foreground">In {showHidden(folder)}</p>}
      {denying ? (
        <Reason label="Deny" placeholder="Tell the agent what to do instead (optional)" disabled={sent} armed={armed} onSend={(message) => void answer('deny', message ? { message } : {})} onClose={() => (setDenying(false), region.current?.focus({ preventScroll: true }))} />
      ) : null}
    </Card>
  )
}

function useMedia(query: string) {
  const [media] = useState(() => window.matchMedia?.(query))
  return useSyncExternalStore(
    (changed) => (media?.addEventListener('change', changed), () => media?.removeEventListener('change', changed)),
    () => media?.matches ?? false,
  )
}

/** Several requests at once: one is open, and each other is a line. `bare`: in a card that already says who needs an answer. */
export function Requests({ session, prompts, agent, quiet: asked, bare }: { session: string; prompts: readonly Prompt[]; agent?: string | null; quiet?: boolean; bare?: boolean }) {
  const [picked, setPicked] = useState<string>()
  // A low window has no room for a card until it is asked for.
  const low = useMedia('(max-height: 460px)')
  const page = useContext(OnPage) !== undefined
  const quiet = asked || (low && !page)
  /** Those the person closed. They stay closed. */
  const [closed, setClosed] = useState<readonly string[]>([])
  // `quiet`: inside another view. Nothing opens, and nothing takes the focus, until the person asks.
  const open = prompts.find((one) => one.requestId === picked) ?? (quiet ? undefined : prompts.find((one) => !closed.includes(one.requestId)))
  const toggle = (request: string) => {
    const closing = open?.requestId === request
    setPicked(closing ? undefined : request)
    setClosed(closing ? [...closed, request] : closed.filter((one) => one !== request))
  }
  // On a page with cards of many sessions this is one of them, and says how many come after it.
  if (page) return <Permission key={prompts[0]!.requestId} session={session} prompt={prompts[0]!} more={prompts.length - 1} agent={agent} />
  if (prompts.length === 1 && open) return <Permission key={open.requestId} session={session} prompt={open} more={0} agent={agent} />
  return (
    <div role="group" aria-label={needsLabel(prompts)} className="flex min-h-0 flex-col gap-2">
      <div className={cn('flex min-h-0 flex-col', bare ? '-mx-2' : cn('rounded-md bg-card p-1', open || asked ? 'shadow-panel' : 'shadow-asks'))}>
        {!bare && (
          <h2 className="flex items-center gap-2 px-2 py-1.5 text-sm font-medium text-foreground">
            <span className="size-2 shrink-0 rounded-full bg-waiting" />
            {needsLabel(prompts)}
          </h2>
        )}
        <div className="scroll-y max-h-36">
          {prompts.map((prompt, at) => (
            <Line key={prompt.requestId} at={at} session={session} prompt={prompt} agent={agent} open={prompt === open} onToggle={() => toggle(prompt.requestId)} />
          ))}
        </div>
      </div>
      {open && <Permission key={open.requestId} session={session} prompt={open} more={0} agent={agent} />}
    </div>
  )
}

function Line({ at, session, prompt, agent, open, onToggle }: { at: number; session: string; prompt: Prompt; agent?: string | null; open: boolean; onToggle(): void }) {
  const { sent, error, answer, sending } = useAnswer(session, prompt.requestId)
  const label = useRef<HTMLSpanElement>(null)
  const place = useRef<HTMLSpanElement>(null)
  const [cut, setCut] = useState(true)
  const { line, whole } = lineOf(agent, prompt)
  const folder = prompt.ask && folderOf(prompt.ask.input)
  useLayoutEffect(() => {
    const part = label.current!
    const parts = [part, place.current].filter((one) => one !== null)
    const watch = new ResizeObserver(() => setCut(parts.some((one) => one.scrollWidth > one.clientWidth)))
    parts.forEach((one) => watch.observe(one))
    return () => watch.disconnect()
  }, [line, folder])
  // A line that is cut, or is not all of it, has to be read in its card first.
  const quick = whole && !cut && prompt.options.some(({ decision }) => decision === 'allow')
  // The one above it can go away under the pointer, and Review can become Allow there.
  const aim = useAim(`${at} ${quick} ${open}`, !sent)
  return (
    <>
      <div className={cn('flex min-h-8 items-center gap-1 rounded-sm pr-1', open ? 'bg-selected' : 'hover:bg-hover')}>
        <button type="button" aria-expanded={open} onClick={onToggle} className="flex min-w-0 flex-1 items-center gap-2 rounded-sm py-1 pl-2 text-left text-sm">
          <Chevron open={open} />
          {prompt.ask && (toolKind(prompt.ask.tool) === 'mcp' ? <ToolLogo service={serviceOf(prompt.ask.tool, prompt.ask.input)} /> : <Icon icon={ICONS[toolKind(prompt.ask.tool)]} size={14} className="shrink-0 text-faint" />)}
          <span className="flex min-w-0 flex-1 flex-col">
            <span ref={label} className={cn('truncate whitespace-pre', !(prompt.ask && toolKind(prompt.ask.tool) === 'mcp') && 'font-mono')}>
              {line}
            </span>
            {folder && (
              <span ref={place} className="truncate text-xs text-faint">
                In {showHidden(folder)}
              </span>
            )}
          </span>
        </button>
        {sent ? (
          <span className="px-2 text-xs text-muted-foreground">{sending}</span>
        ) : (
          !open && (
            <>
              <Button size="sm" variant="ghost" onClick={() => void answer('deny')}>
                Deny
              </Button>
              <Button size="sm" {...(quick ? aim(() => void answer('allow')) : { onClick: onToggle })}>
                {quick ? 'Allow' : 'Review'}
              </Button>
            </>
          )
        )}
      </div>
      {error && (
        <p role="alert" className="px-2 pb-1 text-xs wrap-anywhere text-destructive">
          {error}
        </p>
      )}
    </>
  )
}
