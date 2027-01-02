import { useContext, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react'
import { showHidden } from '@shared/links'
import { type Prompt, useSessionRow } from '@/models/sessions'
import { cn } from '@/lib/cn'
import { keysLabel } from '@/models/keys'
import { agentName } from '@/lib/format'
import { openTool } from '@/models/pane'
import { platform } from '@/services/platform'
import { askedOf, serviceCall, serviceOf, serviceTarget, toolKind, toolWords } from '@/lib/toolWords'
import { CallPicture } from './CallLogo'
import { BoxSide, Button, Chevron, MenuItem, SplitButton } from '@/ui'
import { useAim } from '@/ui/aim'
import { commandOf, folderOf, isShownRun, lineOf, needsLabel, placeLine } from '../request'
import { featureOf } from '../prompts'
import { CopyButton } from './Actions'
import { Card, type CardProps, InRow, OnPage, useAnswer, useGuard, useWhole, YesKeys } from './Card'
import { Request, requestText } from './Request'
import { ToolLogo } from './ServiceLogo'

/** "Send message #releases", "Run a command": as its row says it. The request under it says the rest. */
function aboutOf({ tool, input }: NonNullable<Prompt['ask']>): { does: string; to?: string; code?: boolean } {
  const words = toolWords(tool, input)
  // The logo beside it names a service that people know. Any other's raw name is in the verb.
  const service = !!serviceCall(tool, input)
  const file = input.file_path
  if (!service && typeof file === 'string' && file) return { does: words.verb, to: file, code: true }
  const does = service ? words.verb : words.wants
  return { does: showHidden(does.slice(0, 1).toUpperCase() + does.slice(1)), to: (service && serviceTarget(askedOf(tool, input))) || undefined }
}

/** What the agent wants to do. Allow comes once the whole of it was in view. */
export function Permission({ session, prompt, more, agent }: CardProps) {
  const { sent, error, answer, sending } = useAnswer(session, prompt.requestId)
  const where = useSessionRow(session)?.where
  const region = useRef<HTMLDivElement>(null)
  const { ask, options } = prompt
  // Without its event the card has one line only, and that line is not the request.
  const needsApp = prompt.kind === 'ui' || featureOf(prompt) !== undefined
  const whole = useWhole(region, ask ? JSON.stringify(ask.input) : '') && !!ask && !needsApp
  const { element, allowing, aimed } = useGuard({ session, request: prompt.requestId, kind: 'permission', whole, allow: () => void answer('allow') })

  const offered = (decision: string) => options.find((option) => option.decision === decision)
  const rules = options.filter(({ decision }) => !['deny', 'allow', 'allowSession'].includes(decision))
  const title = !ask?.tool ? prompt.summary : needsApp ? `${agentName(agent)} needs the Nexus app` : isShownRun(ask.tool) ? `${agentName(agent)} wants to run a command in a terminal you can see` : `${agentName(agent)} wants to ${toolWords(ask.tool).wants}`
  const reason = ask?.description ?? ask?.input.description ?? ask?.input.justification
  const folder = ask && folderOf(ask.input)
  const text = ask && requestText(agent, ask.tool, ask.input)
  const simple = ask && commandOf(agent, ask.tool, ask.input) !== undefined
  // Cards of a page are narrow, and have the buttons of the cards beside them.
  const row = useContext(InRow) !== undefined
  const small = useContext(OnPage) || row ? 'sm' : undefined

  const others = [...options.filter((option) => option.decision === 'allowSession'), ...rules]

  const about = row && ask ? aboutOf(ask) : undefined

  return (
    <Card
      element={element}
      title={showHidden(title)}
      about={
        about && (
          <>
            {about.does}
            {about.to && <span className={cn('text-muted-foreground', about.code && 'font-mono text-xs break-all')}> {showHidden(about.to)}</span>}
          </>
        )
      }
      agent={agent}
      logo={ask && !needsApp && <ToolLogo service={serviceOf(ask.tool, ask.input)} />}
      place={placeLine(where)}
      // A row's question is gone in a moment: only a machine that has to wake first is worth a word.
      note={sent ? (row && sending === 'Sending…' ? undefined : sending) : needsApp ? "This app can't do this. You can only deny it." : undefined}
      error={error}
      more={more}
      footer={
        <>
          {offered('deny') && (
            <Button size={small} variant={row ? 'ghost' : 'secondary'} className={row ? 'bg-hover' : undefined} disabled={sent} onClick={() => void answer('deny')}>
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
          {whole && offered('allow') && (
            // The menu leaves the request in view. In a row that is under the buttons.
            <BoxSide value={row ? 'top' : 'bottom'}>
              <SplitButton
                size={small}
                variant="primary"
                flat={row}
                title={row ? keysLabel('Mod+Enter') : undefined}
                disabled={sent}
                {...allowing}
                more="More ways to allow"
                menu={
                  others.length > 0 &&
                  others.map(({ decision, label, rule }) => (
                    // Where it is remembered is the choice, so the server's words for it stay.
                    <MenuItem key={decision} detail={rule ? showHidden(rule) : undefined} onSelect={() => aimed() && void answer(decision)}>
                      {label}
                    </MenuItem>
                  ))
                }
              >
                Allow
                {!small && (
                  <span className="contents @max-[400px]/footer:hidden">
                    <YesKeys />
                  </span>
                )}
              </SplitButton>
            </BoxSide>
          )}
        </>
      }
    >
      {typeof reason === 'string' && reason && (simple || ask?.description) && <p className="selectable text-sm break-words text-muted-foreground">{showHidden(reason)}</p>}
      {ask ? (
        <div className="relative flex min-h-0 flex-col">
          <Request agent={agent} tool={ask.tool} input={ask.input} region={region} about={about} withCopy={!small} />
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
    </Card>
  )
}

/**
 * A command on a cloud machine opened a sign-in page in the Browser (src/main/web/signIn.ts). The person finishes it
 * there, and the app sends the rest by itself. It waits for the person, but has nothing to allow or deny here.
 */
const isSignIn = (prompt: Prompt) => featureOf(prompt) === 'signIn'
function SignIns({ session }: { session: string }) {
  const desktop = platform().has.desktop
  return (
    <div className="flex min-h-8 items-center gap-2 rounded-md bg-card px-3 py-1 text-sm text-muted-foreground shadow-panel">
      <span className="min-w-0 flex-1 truncate">{desktop ? 'A sign-in page is open in the Browser.' : 'A sign-in page waits in the Nexus desktop app.'}</span>
      {desktop && (
        <Button size="sm" variant="ghost" onClick={() => openTool(session, 'browser')}>
          Show
        </Button>
      )}
    </div>
  )
}

function useMedia(query: string) {
  const [media] = useState(() => window.matchMedia?.(query))
  return useSyncExternalStore(
    (changed) => (media?.addEventListener('change', changed), () => media?.removeEventListener('change', changed)),
    () => media?.matches ?? false,
  )
}

type RequestsProps = { session: string; prompts: readonly Prompt[]; agent?: string | null; quiet?: boolean; bare?: boolean }

/** What the agent wants to do. A sign-in in the Browser is a line above it, not a card. */
export function Requests(props: RequestsProps) {
  const others = props.prompts.filter((one) => !isSignIn(one))
  if (others.length === props.prompts.length) return <RequestList {...props} />
  return (
    <div className="flex min-h-0 flex-col gap-2">
      <SignIns session={props.session} />
      {others.length > 0 && <RequestList {...props} prompts={others} />}
    </div>
  )
}

/** Several requests at once: one is open, and each other is a line. `bare`: in a card that already says who needs an answer. */
function RequestList({ session, prompts, agent, quiet: asked, bare }: RequestsProps) {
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
          {prompt.ask && (toolKind(prompt.ask.tool) === 'mcp' ? <ToolLogo service={serviceOf(prompt.ask.tool, prompt.ask.input)} /> : <CallPicture of={toolKind(prompt.ask.tool)} size={14} />)}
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
