import { createRegistry, type Registry } from '../registry/registry'
import { loadPart, type Part, whole } from '../registry/part'
import type { Need } from '../need'

/**
 * Every main view of the window. A feature merges its own in, next to its `defineRoute`:
 * `declare module '@/models/navigation/route' { interface Routes { inbox: { item?: string } } }`
 * Parameters are strings, so that a route is also an address.
 */
// eslint-disable-next-line @typescript-eslint/no-empty-object-type
export interface Routes {}
export type RouteName = keyof Routes
export type RouteOf<Name extends RouteName> = { name: Name; params: Routes[Name] }
export type Route = { [Name in RouteName]: RouteOf<Name> }[RouteName]

export interface RouteDefinition<Name extends RouteName = RouteName> {
  /** Error reports of a browser name the view by it (shared/clientError.ts). */
  id: Name
  /** `/session/:session`. Parameters that are not in the path go in the query. */
  path: string
  /** What the window is called on this view. */
  title: string
  component: Part<Routes[Name]>
  /** What the sidebar shows beside the rail on this view, in place of a tab's list. */
  list?: Part
  /** False: it is not where the app opens again. */
  restore?: boolean
  /** What of it every organization has: the person stays there when they go to another one. Without it they are on New session. */
  anywhere?(params: Routes[Name]): Routes[Name]
  /** What the view is called while it is in the page, when that is not its address: two addresses can be one view. */
  view?(params: Routes[Name]): string
  /** What of it needs an account: without one, the page says what an account gives (app/Views.tsx). */
  needs?: Need
  /** The view stays when the person goes elsewhere, hidden and at rest (app/Views.tsx). It takes hold of what it needs meanwhile, and answers what lets go of it. */
  keep?(params: Routes[Name]): () => void
}

type Entry = { id: string; path: string; title: string; component: Part<Record<string, string | undefined>>; list?: Part; restore?: boolean; anywhere?(params: Params): Params; view?(params: Params): string; needs?: Need; keep?(params: Params): () => void }
export const routes: Registry<Entry> = createRegistry<Entry>()
export const defineRoute = <Name extends RouteName>(route: RouteDefinition<Name>) => {
  whole(route.component)
  routes.add(route as unknown as Entry)
}

/** Gets a view's code before it opens: the pointer or the keyboard is on what opens it. Answers when it is here, or cannot come. */
export async function warmRoute(name: RouteName) {
  const route = routes.get(name)
  await Promise.all([route?.component, route?.list].map((one) => loadPart(one as Part | undefined).catch(() => {})))
}

type Params = Record<string, string | undefined>

/** The route's address, such as `/session/th_1`. */
export function pathOf(route: Route): string {
  const { path } = routes.get(route.name)!
  const rest = new URLSearchParams()
  const params = { ...(route.params as Params) }
  const base = path.replace(/:(\w+)/g, (_, name: string) => {
    const value = params[name] ?? ''
    delete params[name]
    return encodeURIComponent(value)
  })
  for (const [name, value] of Object.entries(params)) if (value !== undefined) rest.set(name, value)
  return rest.size > 0 ? `${base}?${rest.toString()}` : base
}

/** Reads an address. Undefined, never a throw, for one that no route has. */
export function routeOf(address: string): Route | undefined {
  const [path = '', query = ''] = address.split('?')
  const parts = path.split('/').filter(Boolean)
  for (const { id, path: pattern } of routes.all()) {
    const wanted = pattern.split('/').filter(Boolean)
    if (wanted.length !== parts.length) continue
    const params: Params = {}
    const fits = wanted.every((part, at) => {
      if (!part.startsWith(':')) return part === parts[at]
      try {
        params[part.slice(1)] = decodeURIComponent(parts[at]!)
        return true
      } catch {
        return false
      }
    })
    if (fits) return { name: id, params: { ...params, ...Object.fromEntries(new URLSearchParams(query)) } } as unknown as Route
  }
  return undefined
}
