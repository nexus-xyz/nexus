import { Activity, Component, type ComponentType, memo, type ReactNode, type RefObject, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { NeedsAccount } from '@/features/needs-account'
import { useStanding } from '@/models/account'
import { navigate, pathOf, type Route, routes, useRoute } from '@/models/navigation'
import { holdParts, tryAgain } from '@/models/registry'
import { Button, EmptyState, RESTS_MS, Turn, ViewBar } from '@/ui'

// The main view. The last few views that say so (`keep` of their route) stay in the page when the person goes
// elsewhere, and are there again with the next picture: rows, heights, scroll and all. A hidden one is React's
// Activity: nothing in it listens, so nothing in it draws, whatever its agent does.

/** Hidden views at one time. */
const HIDDEN = 3
/** Elements in a hidden view. A larger one opens again from its data. A usual session has about 1,000. */
const LARGE = 6_000

const keeps = (route: Route) => routes.get(route.name)?.keep !== undefined
/** Views of one route are one view, unless each of them is kept. */
const keyOf = (route: Route) => routes.get(route.name)?.view?.(route.params as Record<string, string>) ?? (keeps(route) ? pathOf(route) : route.name)

function KindTitle({ title }: { title: string | undefined }) {
  useEffect(() => {
    document.title = title ? `${title} · Nexus` : 'Nexus'
  }, [title])
  return null
}

export function Views() {
  const route = useRoute()
  const entry = routes.get(route.name)

  // The one on screen, then the hidden ones, the last seen first.
  const [views, setViews] = useState([route])
  const shown = keyOf(route)
  if (views[0] !== route) setViews([route, ...views.filter((one) => keeps(one) && keyOf(one) !== shown)].slice(0, 1 + HIDDEN))
  const place = useRef<HTMLDivElement>(null)
  // A view that comes back is there at once: its cards were `display: none`, and would arrive again. So a hidden one is
  // marked (`data-back`, tokens.css). The mark goes once the window rests: every part of the view is looked at again then.
  useLayoutEffect(() => {
    const all = [...(place.current?.children ?? [])] as HTMLElement[]
    for (const one of all) if (one.dataset.view !== shown) one.dataset.back = ''
    const back = all.find((one) => one.dataset.view === shown)
    const rests = setTimeout(() => delete back?.dataset.back, RESTS_MS)
    return () => clearTimeout(rests)
  }, [shown])
  useLayoutEffect(() => {
    const large = [...(place.current?.children ?? [])].flatMap((one) => (one instanceof HTMLElement && one.inert && one.getElementsByTagName('*').length > LARGE ? [one.dataset.view] : []))
    if (large.length) setViews((all) => all.filter((one) => !large.includes(keyOf(one))))
  }, [shown])

  return (
    <Turn at={place} deep={entry?.list !== undefined} className="contents">
      {/* First, so that its effect runs before those of the views: a view's own name then stands. */}
      <KindTitle title={entry?.title} />
      {/* Always in the same order: a part that moves in the page loses its scroll. */}
      {views
        .map((one) => ({ one, key: keyOf(one) }))
        .sort((a, b) => (a.key < b.key ? -1 : 1))
        .map(({ one, key }) => (
          // Inert: what looks for the message box or the cursor passes it by.
          <div key={key} data-view={key} inert={key !== shown} className="contents">
            <View route={one} shown={key === shown} />
          </div>
        ))}
    </Turn>
  )
}

const View = memo(function View({ route, shown }: { route: Route; shown: boolean }) {
  const entry = routes.get(route.name)
  const kept = !shown
  const without = useStanding() === 'none'
  useEffect(() => (kept ? entry?.keep?.(route.params as Record<string, string>) : undefined), [kept, entry, route])
  const drawn = useRef(false)
  const saw = useCallback(() => void (drawn.current = true), [])
  const Shown = entry?.component as ComponentType<object> | undefined
  if (!Shown) return null
  if (without && entry?.needs)
    return (
      <>
        <ViewBar />
        <div className="scroll-y flex min-h-0 flex-1 flex-col">
          <NeedsAccount what={entry.needs} onClose={() => navigate('home')} className="m-auto w-full max-w-88" />
        </div>
      </>
    )
  return (
    <Activity mode={shown ? 'visible' : 'hidden'}>
      <ViewBoundary>
        <Suspense fallback={<Coming shown={drawn} />}>
          <Shown {...route.params} />
          <Drawn tell={saw} />
        </Suspense>
      </ViewBoundary>
    </Activity>
  )
})

/** The view was on screen. */
function Drawn({ tell }: { tell(): void }) {
  useEffect(tell, [tell])
  return null
}
/** A view that loads. One that was drawn already must never come back to this: it is hidden meanwhile with its message
 *  box, and what the person types goes nowhere. A part in it that loads later needs a `<Suspense>` of its own. With the
 *  made-up servers this is an error, so pictures and tests fail on it. */
function Coming({ shown }: { shown: RefObject<boolean> }) {
  useEffect(() => {
    if (shown.current && import.meta.env.VITE_NEXUS_FAKE) console.error('A part that loads hid the whole view. Give it a <Suspense> of its own.')
  }, [shown])
  // What is drawn when nothing else is to do, such as a sidebar that is put away, comes after it.
  useEffect(() => holdParts(), [])
  return (
    <>
      <ViewBar />
      <i data-coming hidden />
    </>
  )
}

/** A view that breaks leaves the rest of the window alone. */
class ViewBoundary extends Component<{ children: ReactNode }, { error?: Error }> {
  override state: { error?: Error } = {}
  static getDerivedStateFromError(error: Error) {
    return { error }
  }
  override render() {
    if (!this.state.error) return this.props.children
    return (
      <>
        <ViewBar />
        <EmptyState
          className="flex-1"
          title="This view stopped working"
          description={this.state.error.message}
          action={<Button onClick={() => void tryAgain(this.state.error, () => this.setState({ error: undefined }))}>Try again</Button>}
        />
      </>
    )
  }
}
