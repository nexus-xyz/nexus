import { isDefaultInterface } from '@/models/defaultInterface'
import { kept } from '@/models/kept'
import { useNavigation } from '@/models/navigation'
import { dropAbout, notify } from '@/models/notices'
import { openTool } from '@/models/pane'
import { type Arrangement, setThemeArrangement } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { platform } from '@/services/platform'
import { type Answer, checkLayout, type CheckedLayout, pageNotice, type ThemePage } from './themeRules'

// The worn colour theme's layout (crates/nexus-theme-rules/src/layout.rs) as an arrangement of the registries
// (docs/ARRANGEMENT.md), over the person's own. And its page: the shared rules say when the person is asked first
// (a theme picked here) and when a notice offers it (a theme that arrives already worn). A default-interface window
// wears no layout and offers no page.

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

/**
 * Wears `theme`'s layout over the person's own arrangement. None, or a theme the rules refuse: the person's own. The
 * rules answer at once, so a later theme can never be overtaken by an earlier one's answer.
 */
export function wearLayout(theme: unknown) {
  const checked = isDefaultInterface() ? null : checkLayout(theme)
  setThemeArrangement(checked && arrangementOf(checked))
}

/** What the person answered on this device about a theme's page, by the theme version's hash (it covers the page). */
const answers = kept<Answer>('theme-page', { stays: true })
/** Pages of themes being saved after the person pressed Apply: agreed for now, kept only once the theme is worn. */
const applying = new Set<string>()
const answerOf = (page: ThemePage) => (applying.has(page.hash) ? 'agreed' : (answers.getState()[page.hash] ?? null))
const NOTICE = 'theme-page'

/** The page in the Browser of the open session. False when it did not open: on the home screen, or refused. */
async function openPage(url: string): Promise<boolean> {
  const session = sessionOf(useNavigation.getState().route)
  if (!session || !platform().has.desktop) return false
  openTool(session, 'browser')
  const { openAddress } = await import('@/features/browser')
  return openAddress(session, url, true).catch(() => false)
}

/**
 * The question before a theme with a page is worn here: its host only, never the path. Nothing opens the page by itself
 * yet, so it says what Open does, whatever the layout's `openOnStart`.
 */
export const question = (host: string) => `This theme suggests ${host}. You can open it in the Browser.`

/**
 * Picking `theme` here: the question to ask first, or null when the rules ask nothing (no page, or one this device
 * already agreed to). `apply` saves the theme after the person's Apply: their answer is kept only when it is saved.
 */
export function askBeforeWearing(theme: unknown): { question: string; apply(save: () => Promise<boolean>): Promise<boolean> } | null {
  const notice = pageNotice(nameOf(theme), theme, answerOf, 'picked')
  if (notice?.decision !== 'ask') return null
  const { hash } = notice.page
  return {
    question: question(notice.host),
    async apply(save) {
      applying.add(hash)
      try {
        const saved = await save()
        if (saved) answers.put(hash, 'agreed')
        return saved
      } finally {
        applying.delete(hash)
      }
    },
  }
}

const nameOf = (theme: unknown) => String((theme as { name?: unknown } | null)?.name ?? 'theme')

/**
 * `theme` arrived worn (from the account, or at start): offer its page when the rules say so. Not now keeps this
 * version's page closed on this device for good (the rules' `closed`); a new version of the theme asks again. Closing
 * the notice answers nothing.
 */
export function offerPage(theme: unknown) {
  const notice = isDefaultInterface() ? null : pageNotice(nameOf(theme), theme, answerOf, 'synced')
  if (notice?.decision !== 'offer') return dropAbout(NOTICE)
  const { page, host } = notice
  notify(`${page.name} suggests ${host}.`, {
    stays: true,
    about: NOTICE,
    action: {
      label: 'Open',
      // Agreed only once the page is open: on the home screen nothing opens, and the theme asks again next time.
      run: () => void openPage(page.url).then((opened) => opened && answers.put(page.hash, 'agreed')),
    },
    other: { label: 'Not now', run: () => answers.put(page.hash, 'not_now') },
  })
}
