import { type CSSProperties, startTransition, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { IdeBar, IdeEdge, IdeFiles } from '@/features/ide'
import { OfflineStrip, SafetyCards } from '@/features/safety'
import { SidePane } from '@/features/side-pane'
import { Sidebar, SidebarRail } from '@/features/sidebar'
import { TerminalPanel } from '@/features/terminal'
import { botOf, sessionWidth, useIdeRoom, useIdeSizes, useIsIde, usePaneSession, usePlace } from '@/models/ide'
import { hasOwnBack, useNavigation, useRoute } from '@/models/navigation'
import { LAID_OVER, closePane, useMaximized, useOpenTool, usePane } from '@/models/pane'
import { idle } from '@/models/registry'
import { useHasMachine, useOpenSession, useSessionRow, useSidebar } from '@/models/sessions'
import { foldSidebar, RAIL, SIDEBAR, setSidebarWidth, usePhone, useSettings, useSidebarOver, useSidebarShown } from '@/models/settings'
import { usePanel } from '@/models/workbench/panel'
import { isProjectPlace } from '@/models/workbench/place'
import { platform } from '@/services/platform'
import { cn } from '@/lib/cn'
import { coverWhile, slideAway, slideFrom, Splitter, stretchFrom } from '@/ui'
import { Views } from './Views'
import { FORWARD, PHONE_BUTTON, BUTTONS, RailButtons, WindowButtons } from './WindowButtons'
import { lightsRoom } from '@shared/titleBar'

// The window: on its ground the title bar and the sidebar's rail, and one card with the rest: the list, the main view and
// the side pane of the open session, with a line between them. In a tiny window the card is all there is: no ground, no
// bar and no round corners cost it room. There each view's own bar (ui/ViewBar) holds the window's buttons too, and this
// says how much room they take.

interface Place {
  width: number
  /** Where the column of the conversation starts in the page. */
  lane?: number
}
function placeOf(page: HTMLElement | null): Place | undefined {
  if (!page?.offsetWidth) return
  const lane = page.querySelector('[data-view]:not([inert]) [data-bottom-bar]')
  // Both are on the same way while they slide, so what is between them is not.
  return { width: page.offsetWidth, lane: lane ? lane.getBoundingClientRect().left - page.getBoundingClientRect().left : undefined }
}

/** A sidebar that is put away costs nothing while the app starts, which a slow phone feels: it is drawn once the lists are
 *  here and nothing else is to do, so that it still opens at once. Or when it is opened. */
function useSidebarDrawn(shown: boolean): boolean {
  const [drawn, setDrawn] = useState(shown)
  if (shown && !drawn) setDrawn(true)
  const listed = useSidebar((s) => s.loaded)
  useEffect(() => {
    if (drawn || !listed) return
    let gone = false
    void idle().then(() => gone || startTransition(() => setDrawn(true)))
    return () => void (gone = true)
  }, [drawn, listed])
  return drawn || shown
}

export function Shell() {
  // In the IDE the editor takes the page and the session is a column beside it. The files are where the sidebar was.
  const at = usePlace()
  const known = useSessionRow(at) !== undefined || (at !== undefined && isProjectPlace(at))
  // A bot's page keeps its own layout: the editor is a session's.
  const onBot = useNavigation((s) => botOf(s.route) !== undefined)
  const ide = useIsIde(at) && known && !onBot
  const sizes = useIdeSizes()
  const room = useIdeRoom()
  // The terminals under the page: at their largest they are all there is of it.
  const machine = useHasMachine(at)
  const large = usePanel(at).show === 'maximized' && machine
  // A phone shows one of them at a time: the editor has the page, and the session comes back when it is closed.
  const phone = usePhone()
  const ideWide = ide && !phone
  const sidebar = useSidebarShown() && !ideWide
  // Over the page in a tiny window, so that the title keeps its room: a press beside it puts it away.
  const tiny = useSidebarOver()
  const over = tiny && !ideWide
  const docked = sidebar && !over
  const drawn = useSidebarDrawn(sidebar)
  const width = useSettings((s) => s.sidebarWidth)
  // The pane stands beside a session, and beside a bot's page with the session that it looks into.
  const open = useOpenSession()
  const session = usePaneSession()
  const tool = useOpenTool(session)
  // The pane can take the main view's place too.
  const max = useMaximized(session) && !!tool && !phone
  const { has, os } = platform()
  // In a narrow window the pane lies over the conversation instead of squeezing it, and a press beside it puts it away.
  const drawer = usePane((s) => s.narrow) && !!tool && !max
  const route = useRoute()
  // A narrow window gives the main view the room first.
  const shownWidth = `min(${width}px, max(${SIDEBAR.min}px, 36vw))`
  const zoom = useSettings((s) => s.zoom)
  const lights = has.ownTitleBar && os === 'mac' ? lightsRoom(zoom) : 0
  // Windows and Linux draw the window's buttons over the page, and say where they leave room.
  const controls = has.ownTitleBar && os !== 'mac' ? 'calc(100vw - env(titlebar-area-x, 0px) - env(titlebar-area-width, 100vw))' : '0px'

  // The page slides from where its middle was, as one move with the sidebar. Not at the start: only a press slides. Beside
  // an open pane it would slide over it, so it goes there at once.
  const page = useRef<HTMLElement>(null)
  const aside = useRef<HTMLDivElement>(null)
  const was = useRef(docked)
  const stays = over || large || !!(session && tool)
  const wasIde = useRef(ide)
  useLayoutEffect(() => {
    if (was.current === docked) return
    was.current = docked
    // Into the IDE and back the page has another place: it does not slide there.
    const turned = wasIde.current !== ide
    wasIde.current = ide
    if (turned) return
    coverWhile(aside.current, docked)
    if (stays || !page.current) return
    const by = (docked ? -1 : 1) * (aside.current?.offsetWidth ?? 0)
    const how = docked ? 'panel' : 'panel-out'
    slideFrom(page.current, by / 2, 0, how)
    stretchFrom(page.current.querySelectorAll<HTMLElement>('.slide-bar'), by, how)
  }, [docked, stays, ide])

  // The pane comes in and goes as one panel, and the page goes with it: its text from its old left edge to the new one.
  // One that took the window leaves the same way, over the page that comes back under it.
  // Only a press does it: another session has its own pane, there or not. A website or a film is a view of its own that
  // main lays over the page: it does not slide.
  const pane = useRef<HTMLDivElement>(null)
  const now = { session, tool, max, drawer }
  const [had, setHad] = useState(now)
  const forward = useNavigation((s) => s.forward.length > 0)
  const back = useNavigation((s) => s.back.length > 0)
  /** The pane that was closed, while it still leaves. */
  const [leaving, setLeaving] = useState<typeof now>()
  if (had.session !== session || had.tool !== tool || had.max !== max || had.drawer !== drawer) {
    setHad(now)
    setLeaving(had.tool && !tool && had.session === session && !LAID_OVER.has(had.tool) ? had : undefined)
  }
  const shown = session && tool ? now : leaving
  const last = useRef({ session, open: !!tool, max })
  const place = useRef<Place>(undefined)
  const comeBack = useRef<() => number>(undefined)
  // Where things are before a change of the pane is drawn: this hears it first.
  useLayoutEffect(() => usePane.subscribe(() => void (place.current = placeOf(page.current))), [])
  useLayoutEffect(() => {
    const before = last.current
    last.current = { session, open: !!tool, max }
    const far = comeBack.current?.()
    comeBack.current = undefined
    if (before.session !== session || before.open === !!tool || max) return
    // Beside the editor no text has to find its line again.
    if (ide || large) return void (tool || requestAnimationFrame(() => setLeaving(undefined)))
    const width = pane.current?.offsetWidth ?? 0
    if (tool && !LAID_OVER.has(tool)) slideFrom(pane.current, far ?? width)
    if (!tool && pane.current)
      comeBack.current = slideAway(pane.current, width, () => {
        comeBack.current = undefined
        setLeaving(undefined)
      })
    const [was, is] = [place.current, placeOf(page.current)]
    // A drawer lies over the page, which keeps its width.
    if (!page.current || !was || !is || was.width === is.width) return
    const how = tool ? 'panel' : 'panel-out'
    const by = is.width - was.width
    const x = was.lane === undefined || is.lane === undefined ? -by / 2 : was.lane - is.lane
    slideFrom(page.current, x, 0, how)
    stretchFrom(page.current.querySelectorAll<HTMLElement>('.slide-bar'), by, how, x)
  }, [session, tool, max, ide, large])

  // A tool in a window of its own has nothing around it.
  if (route.name === 'tool-window')
    return (
      <div className="flex h-full bg-background text-base text-foreground">
        <Views />
      </div>
    )

  // Only in a tiny window do the views' bars hold the window's buttons.
  const lead = tiny && phone ? `${lights + PHONE_BUTTON * (1 + Number(route.name !== 'home') + Number(back && !hasOwnBack(route)) + Number(forward))}px` : tiny ? `${lights + BUTTONS + (forward ? FORWARD : 0)}px` : '0px'
  const trail = tiny ? controls : '0px'
  const beside = shown?.session && shown.tool && (
    <div
      ref={pane}
      inert={!tool}
      aria-hidden={!tool || undefined}
      className={cn(shown.drawer ? 'absolute inset-y-0 right-0 z-20 flex bg-cover shadow-pop' : cn('z-1 flex min-w-70 shrink', tool ? 'relative' : 'absolute inset-y-0 right-0'), shown.max && 'min-w-0 flex-1', !tool && shown.max && 'w-full bg-sheet')}
      style={{
        // The desktop app's drawer sizes: a page takes more than the other tools.
        width: shown.drawer && phone ? '100%' : shown.drawer ? `min(${shown.tool === 'artifacts' ? '600px' : '380px'}, calc(100% * ${shown.tool === 'artifacts' ? 1 : 0.92}))` : undefined,
        '--bar-lead': shown.max && !docked && !ide ? lead : '0px',
        '--bar-trail': ide ? '0px' : trail,
      } as CSSProperties}
    >
      <SidePane session={shown.session} tool={shown.tool} drawer={shown.drawer} />
    </div>
  )
  const terminals = at && <TerminalPanel place={at} bar={ide ? undefined : { lead: docked ? '0px' : lead, trail }} />

  return (
    <div
      className={cn('relative flex h-full overflow-clip bg-window text-base text-foreground', !tiny && (has.ownTitleBar ? 'pt-9 pr-2 pb-2' : 'pt-2 pr-2 pb-2'))}
      // A view's bar in a tiny window: as high as the window's buttons, and in a browser with room for a finger. In a card
      // the ground under it is a part of the air under the message box.
      style={{ ...(tiny ? (has.ownTitleBar ? { '--spacing-bar': '36px' } : { '--spacing-bar': '44px', '--bar-air': '8px' }) : { '--page-foot': '10px' }) } as CSSProperties}
    >
      {!tiny && has.ownTitleBar && <div aria-hidden className="drag absolute inset-x-0 top-0 h-9" />}
      {(tiny || has.ownTitleBar) && <WindowButtons lead={lights} width={shownWidth} sidebar={sidebar} files={ideWide ? sizes.files : undefined} tiny={tiny} own={has.ownTitleBar} />}
      {!tiny && <SidebarRail head={has.ownTitleBar ? undefined : <RailButtons sidebar={sidebar} files={ideWide ? sizes.files : undefined} />} />}
      <div className={cn('relative flex min-w-0 flex-1 overflow-clip bg-sheet', !tiny && 'rounded-md shadow-panel')}>
        {/* The room changes at once and the parts slide there: a width that changes lays the transcript out on each frame. */}
        <div className={cn('relative flex shrink-0', over ? 'z-21' : 'z-1')} style={{ width: docked ? `calc(${shownWidth} - ${RAIL}px)` : 0 }} inert={!sidebar}>
          <div
            ref={aside}
            className={cn('slide-panel flex h-full shrink-0 flex-col', over && (has.ownTitleBar ? 'px-2 pt-9 pb-2' : 'p-2'), !sidebar && 'invisible -translate-x-full')}
            style={{ width: over ? `calc(${shownWidth} + 8px)` : `calc(${shownWidth} - ${RAIL}px)` }}
          >
            {drawn && <Sidebar floats={over} head={over && !has.ownTitleBar} />}
          </div>
        </div>
        {docked && (
          <div role="region" aria-label="Sidebar width" className="contents">
            <Splitter value={width} {...SIDEBAR} onChange={setSidebarWidth} onReset={() => setSidebarWidth(SIDEBAR.usual)} className="relative z-10 -mx-[3px]" />
          </div>
        )}
        <div
          className="relative flex min-w-0 flex-1 flex-col"
          onPointerDown={(e) => {
            // React passes on a press in a dialog or a menu that the pane opened, and that lies outside of this.
            const here = e.currentTarget.contains(e.target as Node)
            if (drawer && session && here && !pane.current?.contains(e.target as Node) && !(e.target as Element).closest('[data-keeps-drawer]')) closePane(session)
          }}
        >
          {ide && at && <IdeBar place={at} lead={lead} trail={trail} />}
          <div className={cn('relative flex min-h-0 flex-1', large && !ide && 'hidden')}>
            {ide && at && (
              <div className="flex min-w-0 flex-1 flex-col">
                <div className={cn('relative flex min-h-0 flex-1', large && 'hidden')}>
                  {!max && <IdeFiles place={at} />}
                  {beside}
                </div>
                {terminals}
              </div>
            )}
            {ideWide && sizes.session && <IdeEdge />}
            {/* Always the same element, so the session keeps its place, its scroll and the words in its box. */}
            <main
              ref={page}
              className={cn('flex min-w-0 flex-col [anchor-name:--page]', ide ? cn('shrink-0 border-l border-border', (phone || !sizes.session) && 'hidden!') : cn('flex-1', session && tool && !drawer && 'min-w-100!', max && 'hidden!'))}
              style={{ width: ide ? sessionWidth(room, sizes.width, sizes.files) : undefined, '--bar-slide': docked ? undefined : 'var(--panel-out)', '--bar-lead': docked || ide ? '0px' : lead, '--bar-trail': ide || (session && tool && !drawer) ? '0px' : trail } as CSSProperties}
            >
              {!open && <OfflineStrip />}
              <Views />
            </main>
            {!ide && beside}
          </div>
          {!ide && terminals}
        </div>
        {/* Beside the sidebar that lies over the page: a press here only puts it away. */}
        {over && <div data-sidebar-shade className={cn('shade no-drag absolute inset-0 z-20 bg-scrim', !sidebar && 'pointer-events-none opacity-0')} onPointerDown={foldSidebar} />}
      </div>
      <SafetyCards under={over} />
    </div>
  )
}
