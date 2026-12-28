import { Component, type ComponentType, createElement, lazy, type LazyExoticComponent, type ReactNode, useState } from 'react'
import { idle, watchHands } from '@/lib/idle'
import { loadAgain } from '@/lib/whenLoaded'
import { loadPageAgain } from '@/services/newBuild'

export { holdParts, idle } from '@/lib/idle'

/** A component, or one that loads when it is first shown (`part`). */
export type Part<Props = object> = LazyExoticComponent<ComponentType<Props>> | ComponentType<Props>

type Load = () => Promise<unknown>
const first: Load[] = []
const loads: Load[] = []
const inSession: Load[] = []

/**
 * `part(() => import('./components/Terminal').then((m) => m.Terminal))`. Big features stay out of the first load, and
 * still open at once: `preloadParts` gets them all when the app is idle. `'first'`: what a session shows when it opens.
 * `'session'`: that too, and the session comes with it, so it never shows after the rest of the session.
 * One that is here is drawn in the same frame. (A `lazy` alone shows its fallback first, also for what it has.)
 *
 * One that does not come takes nothing else down: it stays away and is tried again. Without a network it waits for that,
 * as its `<Suspense>` shows. Only what is all there is in its place says that it did not come (`whole`).
 */
export function part<Props>(load: () => Promise<ComponentType<Props>>, when?: 'first' | 'session'): LazyExoticComponent<ComponentType<Props>> {
  let here: ComponentType<Props> | undefined
  const get = async () => {
    if (!here && away()) throw new Error('No network.')
    return (here ??= await loadAgain(load))
  }
  ;(when ? first : loads).push(get)
  if (when === 'session') inSession.push(get)
  // React keeps what came of a `lazy`, also that it failed: the next try needs a new one.
  const later = (): ComponentType<object> =>
    lazy(async () => {
      try {
        return { default: (await withNetwork(get)) as ComponentType<object> }
      } catch (error) {
        throw new Missing(error, () => void (Later = later()))
      }
    })
  let Later = later()
  // Which of the two is fixed for as long as it is on screen: another component would lose what is in it.
  const one: ((props: Props) => ReactNode) & { load: Load; whole: boolean } = Object.assign(
    function Shown(props: Props) {
      const now = () => (here as ComponentType<object> | undefined) ?? Later
      const [Now, setNow] = useState(now)
      const [came] = useState(() => here !== undefined)
      const drawn = createElement(Now, props as object)
      return came || one.whole ? drawn : createElement(StaysAway, { again: () => setNow(now), children: drawn })
    },
    { load: get, whole: false },
  )
  return one as unknown as LazyExoticComponent<ComponentType<Props>>
}

/** A part that is all there is in its place, such as a page: when it does not come, the person has to hear it. */
export function whole<P extends object>(one: P): P {
  if ('whole' in one) one.whole = true
  return one
}

/** The code of a part did not come. `renew`: whoever draws it again calls this first. Not sooner: React would load it
 *  again and again, and never say so. */
class Missing extends Error {
  constructor(
    cause: unknown,
    readonly renew: () => void,
  ) {
    super(cause instanceof Error ? cause.message : String(cause), { cause })
  }
}

/** A page of a website without a network. The app on a computer has its files beside it. */
const away = () => navigator.onLine === false && location.protocol.startsWith('http')
/** Chromium never asks again for a file that failed once, so nothing is asked for while it cannot come. */
async function network() {
  while (away()) await new Promise((back) => window.addEventListener('online', back, { once: true }))
}
/** "Try again" of a place whose part did not come. Chromium gets such a file only in a new page. What is typed is kept
 *  (models/drafts.ts), and without Nexus the page that is here stays: a new one would not come. */
export async function tryAgain(error: unknown, again: () => void) {
  if (error instanceof Missing) {
    if (await loadPageAgain()) return
    error.renew()
  }
  again()
}

async function withNetwork<T>(load: () => Promise<T>): Promise<T> {
  for (;;) {
    await network()
    try {
      return await load()
    } catch (error) {
      if (!away()) throw error
    }
  }
}

/** The network can be there and Nexus not, which no event tells of. In ms. */
const LATER = 30_000
/** Draws nothing in the place of a part that did not come, until it does. Any other error is not its business. */
class StaysAway extends Component<{ again(): void; children: ReactNode }, { error?: unknown }> {
  override state: { error?: unknown } = {}
  #stop?: () => void
  static getDerivedStateFromError(error: unknown) {
    return { error }
  }
  override componentDidCatch(error: unknown) {
    if (!(error instanceof Missing)) return
    const again = () => {
      this.#stop?.()
      error.renew()
      this.props.again()
      this.setState({ error: undefined })
    }
    const timer = setTimeout(again, LATER)
    window.addEventListener('online', again)
    this.#stop = () => (clearTimeout(timer), window.removeEventListener('online', again))
  }
  override componentWillUnmount() {
    this.#stop?.()
  }
  override render() {
    const { error } = this.state
    if (error !== undefined && !(error instanceof Missing)) throw error
    return error === undefined ? this.props.children : null
  }
}

/** What stands in a session with its first frame. One that does not come leaves its own place empty. */
export const sessionParts = () => Promise.all(inSession.map((load) => load().catch(() => {})))

/** Gets a part now, for a view that must have it in its first frame. */
export const loadPart = async <Props,>(one: Part<Props> | undefined) => (one as { load?: Load } | undefined)?.load?.()

/** Gets `load` when the app is idle, before the parts. For what cannot be a `part`, such as one that must not wait at all. */
export const ahead = (load: Load) => void loads.unshift(load)

export async function preloadParts() {
  watchHands()
  await network()
  await Promise.all(first.splice(0).map((load) => load().catch(() => {})))
  // One at a time, each when nothing else is to do: a session that opens meanwhile never waits for the settings.
  // One that comes can bring more of them: the pages of the settings do.
  for (let load = loads.shift(); load; load = loads.shift()) {
    await idle()
    await network()
    await load().catch(() => {})
  }
}
