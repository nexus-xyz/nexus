import { type Answer, type Arrival, check, type Decision, decide, pageHost, type ThemePage, themePage } from '@shared/nexus-kit/theme-rules'

// The one place this app's theme layout and page notice reach the shared colour theme and layout rules
// (crates/nexus-theme-rules), through the kit's TypeScript port copied into src/shared/nexus-kit/theme-rules.

export type { Answer, Arrival, Decision, ThemePage }

/** A layout as the rules accept it: the Workbench's tools in order (left out: hidden) and the sidebar's places, or null for a part it leaves out. */
export interface CheckedLayout {
  tools: readonly string[] | null
  places: readonly string[] | null
}

type Stored = { json: unknown; layoutJson: { sidePane?: { tabs?: string[] }; sidebar?: string[] } | null }

/**
 * `theme` without its `background`, which the rules here don't check yet: they check the rest, and the background is
 * read on its own (features/backgrounds). TODO: drop this once the kit's rules check `background`.
 */
export function colourPart(theme: unknown): unknown {
  if (typeof theme !== 'object' || theme === null || Array.isArray(theme) || !('background' in theme)) return theme
  return Object.fromEntries(Object.entries(theme).filter(([key]) => key !== 'background'))
}

/** `theme` as the rules keep it on the account, or null when they refuse it (or there is none). */
function stored(theme: unknown): Stored | null {
  if (theme === undefined || theme === null) return null
  const answer = check('account_theme', colourPart(theme))
  return answer.ok ? (answer as unknown as Stored) : null
}

/**
 * The one form of a theme its page is asked about: the theme as the rules keep it on the account. The theme the person
 * picks here and the same theme read back from the server (normalised, with or without a description) are one version.
 */
export const pageForm = (theme: unknown): unknown => stored(theme)?.json ?? null

/** The layout of `theme`, or null when it has none or the rules refuse the theme: then it changes nothing. */
export function checkLayout(theme: unknown): CheckedLayout | null {
  const layout = stored(theme)?.layoutJson
  return layout ? { tools: layout.sidePane?.tabs ?? null, places: layout.sidebar ?? null } : null
}

/** The page the theme's layout opens, its host for the notice, and what to do about it. */
export function pageNotice(id: string, theme: unknown, answer: (page: ThemePage) => Answer | null, arrival: Arrival): { page: ThemePage; host: string; decision: Decision } | null {
  const form = pageForm(theme)
  const page = form === null ? null : themePage(id, form)
  // Built-in themes carry no layout, and an imported one is no catalog theme: nothing here is trusted without asking.
  return page && { page, host: pageHost(page), decision: decide(page, false, answer(page), arrival) }
}
