import { kept } from '@/models/kept'
import { useNavigation } from '@/models/navigation'
import { dropAbout, notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { type Arrangement, setThemeArrangement } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { platform } from '@/services/platform'
import type { Palette } from '@shared/rest/colours'
import { type Answer, checkLayout, type CheckedLayout, pageNotice, type ThemePage } from './themeRules'

// The worn colour theme's layout (crates/nexus-theme-rules/src/layout.rs) as an arrangement of the registries
// (docs/ARRANGEMENT.md), over the person's own. And its page: the shared rules say when the person is asked first
// (a theme picked here) and when a notice offers it (a theme that arrives already worn).

/** What the layout's tools and places are among the registries. One the layout leaves out hides these. */
const TOOLS: Readonly<Record<string, readonly string[]>> = {
  changes: ['tool:changes'],
  files: ['tool:files'],
  browser: ['tool:browser'],
  // No side-pane tool here: its title-bar button and its item of the session menu.
  terminal: ['slot:terminal', 'menu:session.terminal'],
  artifacts: ['tool:artifacts'],
  agents: ['tool:agents'],
}
const PLACES: Readonly<Record<string, readonly string[]>> = { inbox: ['rail:inbox'], artifacts: ['rail:artifacts'] }

/**
 * A layout the rules accepted, as an arrangement: what a list leaves out is hidden, and the rest comes in its order. A
 * part it leaves out keeps the app's own. The rules never let a layout leave out what another way does not open, and
 * a `fixed` entry stays whatever an arrangement says.
 */
export function arrangementOf({ tools, places }: CheckedLayout): Arrangement {
  const of = (named: Readonly<Record<string, readonly string[]>>, list: readonly string[] | null) =>
    list ? { hide: Object.keys(named).filter((id) => !list.includes(id)).flatMap((id) => named[id]!), order: list.flatMap((id) => (named[id] ?? []).filter((one) => !one.startsWith('slot:') && !one.startsWith('menu:'))) } : { hide: [], order: [] }
  const pane = of(TOOLS, tools)
  const sidebar = of(PLACES, places)
  return { hide: [...pane.hide, ...sidebar.hide], order: [...pane.order, ...sidebar.order] }
}

/** The theme as this device wears it (`chosenPalette`): what the page's answers are about too. */
export const wornForm = (theme: Palette): Palette => ({ version: 1, name: theme.name, light: theme.light, dark: theme.dark, ...(theme.layout === undefined ? {} : { layout: theme.layout }) })

let wearing = 0
/** Wears `theme`'s layout over the person's own arrangement. None, or one the rules refuse: the person's own. */
export async function wearLayout(theme: Palette | undefined) {
  const at = ++wearing
  const checked = await checkLayout(theme?.layout).catch(() => null)
  if (at === wearing) setThemeArrangement(checked && arrangementOf(checked))
}

/** What the person answered on this device about a theme's page, by the theme's version (its hash covers the page). */
const answers = kept<Answer>('theme-page', { stays: true })
const answerOf = (page: ThemePage) => answers.getState()[page.hash] ?? null
const NOTICE = 'theme-page'

/** The page in the Browser of the open session. Without one, the answer is kept and the page waits. */
function openPage(url: string) {
  const session = sessionOf(useNavigation.getState().route)
  if (!session || !platform().has.desktop) return
  openTool(session, 'browser')
  void import('@/features/browser').then(({ openAddress }) => openAddress(session, url, true)).catch(() => {})
}

/** The question before a theme with a page is worn here: its host only, never the path. */
export const question = (host: string, onStart: boolean) => (onStart ? `This theme opens ${host} when Nexus starts.` : `This theme opens ${host} in the Browser.`)

/**
 * Picking `theme` here: the question to ask first, and what Apply does about the page, or null when the rules ask
 * nothing (no page, or one this device already agreed to).
 */
export async function askBeforeWearing(theme: Palette): Promise<{ question: string; agree(): void } | null> {
  const worn = wornForm(theme)
  const notice = await pageNotice(worn.name, worn, answerOf, 'picked').catch(() => null)
  if (notice?.decision !== 'ask') return null
  return { question: question(notice.host, notice.page.onStart), agree: () => answers.put(notice.page.hash, 'agreed') }
}

/** `theme` arrived worn (from the account, or at start): offer its page when the rules say so. */
export async function offerPage(theme: Palette | undefined) {
  const notice = theme && (await pageNotice(theme.name, theme, answerOf, 'synced').catch(() => null))
  if (notice?.decision !== 'offer') return dropAbout(NOTICE)
  const { page, host } = notice
  notify(`${page.name} wants to open ${host}.`, {
    stays: true,
    about: NOTICE,
    action: {
      label: 'Open',
      run: () => {
        answers.put(page.hash, 'agreed')
        openPage(page.url)
      },
    },
  })
}
