import type { Answer, Arrival, Decision, ThemePage } from '@shared/nexus-kit/theme-rules'

// The one place this app reaches the shared colour theme and layout rules (crates/nexus-theme-rules), through the kit's
// copy in src/shared/nexus-kit/theme-rules (`npm run core:sync`). Today that is the WebAssembly build, loaded on first
// use so it is no part of the first draw. When the kit's rules become plain TypeScript, only this file changes.

export type { Answer, Arrival, Decision, ThemePage }

const rules = () => import('@shared/nexus-kit/theme-rules').then(({ loadThemeRules }) => loadThemeRules())

/** A layout as the rules accept it: the Workbench's tools in order (left out: hidden) and the sidebar's places, or null for a part it leaves out. */
export interface CheckedLayout {
  tools: readonly string[] | null
  places: readonly string[] | null
}

/** `layout` checked by the rules, or null when they refuse it (or there is none): a refused layout changes nothing. */
export async function checkLayout(layout: unknown): Promise<CheckedLayout | null> {
  if (layout === undefined || layout === null) return null
  const checked = (await rules()).check('layout', layout)
  if (!checked.ok) return null
  const stored = checked.json as { sidePane?: { tabs?: string[] }; sidebar?: string[] }
  return { tools: stored.sidePane?.tabs ?? null, places: stored.sidebar ?? null }
}

/** The page the theme's layout opens, its host for the notice, and what to do about it. */
export async function pageNotice(id: string, theme: unknown, answer: (page: ThemePage) => Answer | null, arrival: Arrival): Promise<{ page: ThemePage; host: string; decision: Decision } | null> {
  const loaded = await rules()
  const page = loaded.themePage(id, theme)
  // Built-in themes carry no layout, and an imported one is no catalog theme: nothing here is trusted without asking.
  return page && { page, host: loaded.pageHost(page), decision: loaded.decide(page, false, answer(page), arrival) }
}
