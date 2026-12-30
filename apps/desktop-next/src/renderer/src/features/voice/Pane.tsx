import { AudioLines, Keyboard, Mic, MicOff, X } from 'lucide-react'
import { type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { navigate, useRoute } from '@/models/navigation'
import { notify } from '@/models/notices'
import { isStart, useLive, useSessionRow } from '@/models/sessions'
import { deviceStore } from '@/models/scope'
import { useSidebarOver } from '@/models/settings'
import { call, platform } from '@/services/platform'
import { cn } from '@/lib/cn'
import { Button, Icon, type IconType, Input, slideFrom, Swap, useLeave } from '@/ui'
import { WORDS } from './call'
import { Mark } from './Mark'
import { hangUp, interrupt, moved, retry, toggleMute, typeWords } from './run'
import { useBoxes, useVoice } from './state'

const WIDTH = 400
/** The page needs this much room for a conversation and the pane beside it. */
const BESIDE = 760

/** The page's width, for whether the pane stands beside the conversation or covers it. */
const useRoom = deviceStore(() => ({ width: 0 }))
function useBeside(): boolean {
  useLayoutEffect(() => {
    const page = document.querySelector('main')
    if (!page) return
    const seen = new ResizeObserver(() => useRoom.setState({ width: page.offsetWidth }))
    seen.observe(page)
    useRoom.setState({ width: page.offsetWidth })
    return () => seen.disconnect()
  }, [])
  return useRoom((s) => s.width >= BESIDE)
}

/** The call that is on: its pane where it was opened, and a line that says so anywhere else. */
export function CallScreen() {
  const place = useVoice((s) => s.place)
  const shown = useBoxes((all) => !!place && (all[place.draft] ?? 0) > 0)
  const route = useRoute()
  if (!place) return null
  const { session } = place
  // Its box comes a moment after its page, and is not there while the session is over.
  const here = !session || shown || (route.name === 'session' && (route.params as { session: string }).session === session)
  return (
    <>
      {session && !isStart(session) && <Follow key={session} session={session} />}
      {here ? <Pane /> : <Away session={session} />}
    </>
  )
}

/** Reads the session of the call, also while another view is open. */
function Follow({ session }: { session: string }) {
  const live = useLive(session, (s) => s)
  useEffect(() => moved(live), [live])
  const there = useSessionRow(session)?.archived === false
  const was = useRef(false)
  useEffect(() => {
    if (there) was.current = true
    else if (was.current) hangUp()
  }, [there])
  return null
}

/** Over the bar at the bottom of the view, such as its message box, and not on it. */
function aboveBar(): number {
  const bars = [...document.querySelectorAll('[data-view]:not([inert]) [data-bottom-bar]')].map((bar) => bar.getBoundingClientRect()).filter((box) => box.height && box.bottom > window.innerHeight - 96)
  return bars.length ? window.innerHeight - Math.min(...bars.map((box) => box.top)) + 8 : 16
}

function Away({ session }: { session: string }) {
  const title = useSessionRow(session)?.title.trim()
  const place = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    // The view under it changes, and its message box grows.
    const put = () => {
      const strip = place.current!
      strip.style.bottom = `${aboveBar()}px`
      // In line with the message box.
      const box = document.querySelector('[data-view]:not([inert]) [data-bottom-bar] [data-box]')?.getBoundingClientRect()
      strip.style.paddingLeft = `${Math.max(16, (box?.left ?? 0) - strip.getBoundingClientRect().left)}px`
    }
    put()
    const again = setInterval(put, 500)
    return () => clearInterval(again)
  }, [])
  const button = (label: string, run: () => void) => (
    <button type="button" onClick={run} className="transition-state h-6.5 shrink-0 rounded-full px-2.5 text-strong hover:bg-hover active:bg-pressed">
      {label}
    </button>
  )
  // At the left: notices come at the right, and End must stay in reach while the microphone is open.
  return (
    <div ref={place} className="pointer-events-none fixed z-20 flex px-4 [left:anchor(left)] [position-anchor:--page] [right:anchor(right)]">
      <div role="status" data-voice-away className="animate-arrive pointer-events-auto flex max-w-130 min-w-0 items-center gap-2 rounded-full bg-menu py-1 pr-1 pl-3 text-sm text-muted-foreground shadow-pop ring-1 ring-ring-menu">
        <Icon icon={AudioLines} size={14} />
        <span className="min-w-0 truncate">Voice call in {title || 'a session'}</span>
        <span className="flex shrink-0">
          {button('Open', () => navigate('session', { session }))}
          {button('End', hangUp)}
        </span>
      </div>
    </div>
  )
}

/** Back to the message box, with the call over. */
function toText() {
  hangUp()
  requestAnimationFrame(() => document.querySelector<HTMLElement>('[data-view]:not([inert]) [data-composer]')?.focus())
}

function Pane() {
  const state = useVoice((s) => s.state)
  const muted = useVoice((s) => s.muted)
  const micOpen = useVoice((s) => s.micOpen)
  const hint = muted ? 'Muted · Unmute to talk' : micOpen ? 'Mic is on · Press Space to interrupt Nexus' : state === 'speaking' ? 'Press Space to interrupt Nexus' : ''
  const [types, setTypes] = useState(false)
  const beside = useBeside()
  const tiny = useSidebarOver()
  const pane = useRef<HTMLElement>(null)
  useLeave(() => pane.current)

  // The pane has the focus itself, and no button: Space must not press End.
  useEffect(() => {
    pane.current!.focus()
    const box = pane.current!
    return () => {
      const lost = !document.activeElement || document.activeElement === document.body || box.contains(document.activeElement)
      if (lost) requestAnimationFrame(() => document.querySelector<HTMLElement>('[data-view]:not([inert]) [data-composer]')?.focus())
    }
  }, [])
  useLayoutEffect(() => {
    if (!beside) return
    const page = document.querySelector<HTMLElement>('main')!
    page.style.paddingRight = `${WIDTH}px`
    page.style.setProperty('--bar-covered', '0px')
    slideFrom(pane.current, WIDTH)
    return () => {
      page.style.paddingRight = ''
      page.style.removeProperty('--bar-covered')
    }
  }, [beside])

  const type = (on: boolean) => {
    setTypes(on)
    if (!on) pane.current!.focus()
  }
  const press = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing || event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
    if (event.key === 'Escape') {
      if ((event.target as Element).closest('[data-voice-type]')) type(false)
      else hangUp()
    } else if (event.key === ' ' && event.target === pane.current) {
      if (useVoice.getState().state === 'speaking') interrupt()
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <aside
      ref={pane}
      tabIndex={-1}
      aria-label="Voice call"
      data-voice-pane={beside ? 'beside' : 'over'}
      onKeyDown={press}
      className={cn('no-drag fixed z-20 flex flex-col items-center overflow-hidden bg-cover text-base text-foreground outline-none [bottom:anchor(bottom)] [position-anchor:--page] [right:anchor(right)] [top:anchor(top)] focus-visible:shadow-none focus-visible:outline-none', !beside && 'animate-fade [left:anchor(left)]')}
      style={beside ? { width: WIDTH } : undefined}
    >
      <div className="flex min-h-0 w-full max-w-140 flex-1 flex-col px-6 pt-3 pb-5">
        {/* In a tiny window Windows and Linux have the window's buttons in this corner. */}
        <div className="flex min-h-8 shrink-0 justify-end" style={{ marginTop: platform().os === 'mac' || !tiny ? undefined : 'calc(env(titlebar-area-height, 12px) - 12px)' }}>
          <button type="button" data-voice-mode onClick={hangUp} className="transition-state press flex h-7 items-center gap-1.5 rounded-full bg-hover px-2.5 text-sm text-strong hover:bg-selected active:bg-pressed">
            <Icon icon={Mic} size={14} />
            Leave voice
            <span className="text-xs text-faint">esc</span>
          </button>
        </div>
        <div className="flex min-h-58 flex-1 flex-col items-center justify-center gap-1">
          <Mark state={state} />
          <span data-voice-word role="status" className="text-title font-medium text-strong">
            <Swap of={state}>{WORDS[state]}</Swap>
          </span>
        </div>
        <Captions types={types} />
        <div className="flex shrink-0 items-start justify-center gap-9 pt-7">
          <Foot
            icon={muted ? MicOff : Mic}
            name={muted ? 'Unmute' : 'Mute'}
            on={muted}
            onClick={(event) => {
              toggleMute()
              // After a click Space interrupts. After Tab it still activates the button.
              if (event.detail > 0) pane.current?.focus()
            }}
          />
          <Foot icon={Keyboard} name="Type" on={types} onClick={() => type(!types)} />
          <Foot icon={X} name="End" filled onClick={hangUp} />
        </div>
        <div className="mt-3.5 min-h-lh shrink-0 text-center text-hint text-faint">{hint}</div>
      </div>
    </aside>
  )
}

/** Mute, Type and End: a round button with its name under it. End is the only filled one. */
function Foot({ icon, name, filled, on, onClick }: { icon: IconType; name: string; filled?: boolean; on?: boolean; onClick: React.MouseEventHandler<HTMLButtonElement> }) {
  return (
    <button type="button" onClick={onClick} aria-pressed={filled ? undefined : on} data-voice-foot={name} className="group flex shrink-0 flex-col items-center gap-2 text-sm text-muted-foreground">
      <span
        className={cn(
          'transition-state press flex size-13 items-center justify-center rounded-full',
          filled ? 'bg-primary text-primary-foreground group-hover:opacity-90 group-active:opacity-80' : 'text-strong ring-1 ring-border ring-inset group-hover:bg-hover group-active:bg-pressed',
          on && 'bg-hover',
        )}
      >
        <Icon icon={icon} size={18} />
      </span>
      {name}
    </button>
  )
}

/** The last thing the person said, and what Nexus says, word by word. The room is fixed, so that the mark never moves. */
function Captions({ types }: { types: boolean }) {
  const heard = useVoice((s) => s.heard)
  const said = useVoice((s) => s.said)
  const problem = useVoice((s) => s.problem)
  const muted = useVoice((s) => s.muted)
  return (
    <div data-voice-captions className="flex min-h-0 shrink basis-58 flex-col gap-2.5 overflow-hidden">
      {heard && (
        <div className="shrink-0">
          <div className="text-xs text-faint">You</div>
          <div data-voice-heard className="selectable line-clamp-2 text-row text-muted-foreground">
            {heard}
          </div>
        </div>
      )}
      {said && <Said text={said} />}
      {problem ? <Trouble problem={problem} /> : muted && <div className="shrink-0 text-sm text-faint">Muted. Unmute to talk.</div>}
      {types && <TypeBox />}
    </div>
  )
}

/** The newest six lines. Older ones go out at the top. */
function Said({ text }: { text: string }) {
  const word = useVoice((s) => s.word)
  const room = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const box = room.current!
    box.toggleAttribute('data-cut', (box.firstElementChild as HTMLElement).offsetHeight > box.offsetHeight + 1)
  })
  const [from, to] = word ?? [text.length, text.length]
  return (
    <div className="flex min-h-0 shrink flex-col">
      <div className="shrink-0 text-xs text-faint">Nexus</div>
      <div ref={room} data-voice-said className="flex max-h-36 min-h-0 shrink flex-col justify-end overflow-hidden data-cut:mask-t-from-[calc(100%-24px)] data-cut:mask-t-to-100%">
        <div className="selectable shrink-0 text-md text-strong">
          {text.slice(0, from)}
          {to > from && <span className="rounded-xs bg-pressed">{text.slice(from, to)}</span>}
          {text.slice(to)}
        </div>
      </div>
    </div>
  )
}

function Trouble({ problem }: { problem: string }) {
  const state = useVoice((s) => s.state)
  const refused = useVoice((s) => s.refused)
  const link = (label: string, run: () => void): ReactNode => (
    <button type="button" onClick={run} className="transition-state text-muted-foreground underline underline-offset-2 hover:text-strong">
      {label}
    </button>
  )
  const privacy = async () => {
    if (!(await call('app.microphone.settings', { page: 'privacy' }).catch(() => false))) notify("Nexus couldn't open the system settings.")
  }
  return (
    <div role="status" data-voice-problem className="flex shrink-0 flex-wrap gap-x-2 gap-y-1 text-sm text-faint">
      {problem}
      {refused && platform().has.desktop && link('Open System Settings', () => void privacy())}
      {state === 'poor' && link('End call and type', toText)}
      {state === 'cant-hear' && link('Try again', retry)}
      {refused && link('End call and type', toText)}
    </div>
  )
}

function TypeBox() {
  const [words, setWords] = useState('')
  const send = () => {
    typeWords(words)
    setWords('')
  }
  return (
    <form
      data-voice-type
      className="flex shrink-0 gap-2 p-px"
      onSubmit={(event) => {
        event.preventDefault()
        send()
      }}
    >
      <Input autoFocus aria-label="Type to Nexus" placeholder="Type to Nexus" value={words} onChange={(event) => setWords(event.target.value)} className="h-9! rounded-full! px-3.5! text-base!" />
      <Button type="submit" className="h-9! rounded-full! px-4! text-base!">
        Send
      </Button>
    </form>
  )
}
