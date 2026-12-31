import { addressBar } from '@/services/address'
import { site } from '@/services/site'
import { readJson, writeJson } from '@/services/persist'
import { deviceStore, onScopeReset } from '../scope'
import { surface } from '../surface'
import { pathOf, type Route, type RouteName, routeOf, type Routes, routes } from './route'

// Where the window is, with its back and forward. `navigate` is the only way to change the main view. The address bar
// follows, so a reload, a link and the browser's own buttons work too.

const MAX = 50
const LAST = 'lastRoute'

interface Journal {
  route: Route
  back: Route[]
  forward: Route[]
}

const home = () => ({ name: 'home', params: {} }) as unknown as Route
/** The view has a way back of its own in its bar, so a phone shows no second one beside it. */
export const hasOwnBack = ({ name, params }: Route) => name === 'meeting' || name === 'pull' || (name === 'inbox' && !!params.open) || (name === 'library' && !!params.open) || (name === 'nexus' && !!params.routine)
export const useNavigation = deviceStore<Journal>(() => ({ route: home(), back: [], forward: [] }))

/** Opens the address of the window, or the view it had when the app closed. Call it once the routes are there. */
export function startNavigation() {
  // Ask Nexus and the Browser's own window show one thing, and must not move where the app opens again.
  if (surface !== 'app') return
  // A window with no address of its own asks for nothing: read as one, `''` would be New session and beat the last view.
  const address = addressBar.read()
  const asked = address ? routeOf(address) : undefined
  const last = routeOf(readJson(LAST, '/', (v): v is string => typeof v === 'string'))
  useNavigation.setState({ route: asked ?? last ?? home(), back: [], forward: [] })
  /** The browser moved by itself, so its address is right already. */
  let moving = false
  const follow = ({ route, back }: Journal, was?: Journal) => {
    const address = pathOf(route)
    if (!moving) addressBar.say(address, was && back !== was.back && back.at(-1) === was.route ? 'new' : 'same')
    if (routes.get(route.name)?.restore !== false) writeJson(LAST, address)
  }
  follow(useNavigation.getState())
  useNavigation.subscribe(follow)
  addressBar.follow((address, steps) => {
    const route = routeOf(address)
    if (!route) return
    if (steps === 0) return go(route)
    moving = true
    travel(route, steps)
    moving = false
  })
}

/** The browser went `steps` through its own list, to `route`. After a reload that list is longer than the journal. */
function travel(route: Route, steps: number) {
  const { route: now, back, forward } = useNavigation.getState()
  const line = [...back, now, ...forward]
  const to = back.length + steps
  if (line[to] && pathOf(line[to]) === pathOf(route)) return useNavigation.setState({ route: line[to], back: line.slice(0, to), forward: line.slice(to + 1) })
  useNavigation.setState({ route, back: [], forward: [] })
}

function go(route: Route) {
  const { route: now, back } = useNavigation.getState()
  if (pathOf(now) === pathOf(route) || !addressBar.enter(pathOf(route))) return
  useNavigation.setState({ route, back: [...back, now].slice(-MAX), forward: [] })
}

type Args<Name extends RouteName> = Record<never, never> extends Routes[Name] ? [params?: Routes[Name]] : [params: Routes[Name]]
const made = <Name extends RouteName>(name: Name, [params]: Args<Name>) => ({ name, params: params ?? {} }) as unknown as Route

export const navigate = <Name extends RouteName>(name: Name, ...params: Args<Name>) => go(made(name, params))

/** Goes to a view that came as an address (`routeOf`). */
export const showRoute = go
/** Changes the view with no step back to this one: a redirect, or something that is gone. */
export const replaceRoute = <Name extends RouteName>(name: Name, ...params: Args<Name>) => {
  const route = made(name, params)
  if (addressBar.enter(pathOf(route))) useNavigation.setState({ route })
}

/** Every view whose parameter `name` is `from` has `to` there now: what it shows got another id. No view opens or goes. */
export function swapParam(name: string, from: string, to: string) {
  const swap = (route: Route): Route => ((route.params as Record<string, string>)[name] === from ? ({ ...route, params: { ...route.params, [name]: to } } as Route) : route)
  const { route, back, forward } = useNavigation.getState()
  if (![route, ...back, ...forward].some((one) => swap(one) !== one)) return
  useNavigation.setState({ route: swap(route), back: back.map(swap), forward: forward.map(swap) })
}

export function goBack() {
  const { route, back, forward } = useNavigation.getState()
  const to = back.at(-1)
  if (to && !addressBar.go(-1)) useNavigation.setState({ route: to, back: back.slice(0, -1), forward: [route, ...forward] })
}

export function goForward() {
  const { route, back, forward } = useNavigation.getState()
  const [to, ...rest] = forward
  if (to && !addressBar.go(1)) useNavigation.setState({ route: to, back: [...back, route], forward: rest })
}

// Another organization does not have these views. The first sign-in of a window keeps the view it opened with. On the
// website another organization is another page, so what ends here is only the sign-in: the person comes back to the view.
let first = true
onScopeReset((_, moved) => {
  const { route } = useNavigation.getState()
  const kept = moved ? routes.get(route.name)?.anywhere?.(route.params as Record<string, string | undefined>) : undefined
  if (!first && !site) useNavigation.setState({ route: kept ? ({ name: route.name, params: kept } as unknown as Route) : home(), back: [], forward: [] })
  first = false
})

export const useRoute = () => useNavigation((s) => s.route)
