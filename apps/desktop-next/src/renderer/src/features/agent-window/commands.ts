import { useDesktop, setPrefs } from '@/models/desktop'
import { presetOf, PRESETS, type Preset, setGlass } from '@/models/glass'
import { navigate, pathOf, type Route, useNavigation } from '@/models/navigation'
import { closePane, togglePane, toolShown } from '@/models/pane'
import { settingsPages, settingsSections, tools } from '@/models/registry'
import { sessionOf } from '@/models/sessions'
import { setFollowEdits, setPinPrompt, setReduceMotion, setTeam, setTheme, setZoom, useSettings } from '@/models/settings'
import { addressesOf } from '@/features/settings'
import * as interfaces from './preview'

// An agent's window commands (`do_app_action`), as the engine sends them to the app that offers `window`: the command's
// name and its fields (crates/nexus-workbench/src/app_actions/window.rs, `WindowCommand`). Each answers as a window of
// the GPUI app does, with the fields the engine's undo reads (`changed`, `was`, `open`). What this app does not do yet
// is refused at once, by name: the engine never waits for it.

/** A result, or a refusal named by a code that its words start with (./take.ts). */
export type Reply = { ok: unknown } | { error: { code: Code; message: string } }
/** The app actions' codes (`OrchCode`), and `unsupported` for what this app does not do yet. */
type Code = 'bad_input' | 'failed' | 'unsupported' | 'ui_unavailable' | 'policy_locked'

type Args = Record<string, unknown>
const refuse = (code: Code, message: string): Reply => ({ error: { code, message } })
const unsupported = (what: string) => refuse('unsupported', `${what} is not in the Nexus app for Electron yet. Do it another way, or ask the person.`)

/** What the main area shows, as `window.read` tells it (GPUI dispatch.rs `view_state`). */
export function viewOf(route: Route): Record<string, unknown> {
  const params = route.params as Record<string, string | undefined>
  switch (route.name) {
    case 'home':
      return { kind: 'new_session' }
    case 'session':
      return { kind: 'session', id: params.session }
    case 'settings':
      return { kind: 'settings', ...(params.section && { section: params.row ? `${params.section}#${params.row}` : params.section }) }
    case 'pull':
      return { kind: 'pull_request', session: params.session, number: params.number }
    default:
      return { kind: route.name, ...params }
  }
}
const view = () => viewOf(useNavigation.getState().route)
const here = () => pathOf(useNavigation.getState().route)

/** One setting of the engine's allowlist (app_actions/settings.rs `KEYS`) that this app keeps: its value as the engine
 *  checks it, and the setter its control in Settings calls. Undefined from `get`: this app cannot read it here. */
interface Setting {
  get(): unknown
  set(value: unknown): void | Promise<boolean>
}
const flag = (value: unknown) => value === true
const prefs = () => useDesktop.getState().state?.prefs
export const SETTINGS: Record<string, Setting> = {
  theme: { get: () => useSettings.getState().theme, set: (value) => setTheme(value as 'system' | 'light' | 'dark') },
  transparency: {
    get: () => {
      const { seeThrough, blur } = useSettings.getState()
      return presetOf({ seeThrough, blur }) ?? { see_through: seeThrough, blur }
    },
    set: (value) => setGlass(typeof value === 'string' ? PRESETS[value as Preset] : { seeThrough: (value as { see_through: number }).see_through, blur: (value as { blur: number }).blur }),
  },
  'text-size': { get: () => Math.round(useSettings.getState().zoom * 100) / 100, set: (value) => setZoom(value as number) },
  'reduce-motion': { get: () => useSettings.getState().reduceMotion, set: (value) => setReduceMotion(flag(value)) },
  'agent-logos': { get: () => useSettings.getState().agentLogos, set: (value) => useSettings.setState({ agentLogos: flag(value) }) },
  'pin-prompt': { get: () => useSettings.getState().pinPrompt, set: (value) => setPinPrompt(flag(value)) },
  'show-team': { get: () => useSettings.getState().team, set: (value) => setTeam(flag(value)) },
  'follow-edits': { get: () => useSettings.getState().followEdits, set: (value) => setFollowEdits(flag(value)) },
  // The installed app's own; a browser has none.
  'open-at-login': { get: () => prefs()?.openAtLogin, set: (value) => setPrefs({ openAtLogin: flag(value) }) },
  'keep-awake': { get: () => prefs()?.keepAwake, set: (value) => setPrefs({ keepAwake: flag(value) }) },
}

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

async function setSetting({ key, value }: Args): Promise<Reply> {
  const setting = typeof key === 'string' && Object.hasOwn(SETTINGS, key) ? SETTINGS[key] : undefined
  if (!setting || setting.get() === undefined) return unsupported(`The setting ${String(key)}`)
  const was = setting.get()
  if (!same(was, value) && (await setting.set(value)) === false) return refuse('failed', `${String(key)} did not change.`)
  const now = setting.get()
  return { ok: { key, value: now, was, changed: !same(now, was) } }
}

async function openSettings({ section }: Args): Promise<Reply> {
  const asked = typeof section === 'string' ? section : ''
  await settingsPages()
  const [page = '', row] = asked.split('#')
  const to = addressesOf(page, row || undefined).find((one) => settingsSections.get(one.section))
  if (!to) return refuse('bad_input', `No Settings page is ${asked}. The pages: ${settingsSections.all().map(({ id }) => id).join(', ')}.`)
  const before = here()
  navigate('settings', { section: to.section, ...(to.row && { row: to.row }) })
  if (useNavigation.getState().route.name !== 'settings') return refuse('failed', 'The Nexus window did not open Settings.')
  return { ok: { view: view(), changed: here() !== before } }
}

function openSession({ session_id: id }: Args): Reply {
  if (typeof id !== 'string' || !id) return refuse('bad_input', 'session_id is a session.')
  const before = here()
  navigate('session', { session: id })
  if (sessionOf(useNavigation.getState().route) !== id) return refuse('failed', 'The Nexus window did not open that session.')
  return { ok: { view: view(), changed: here() !== before } }
}

function sidePane({ open }: Args): Reply {
  const session = sessionOf(useNavigation.getState().route)
  const usual = tools.all()[0]?.id
  if (!session || !usual) return refuse('failed', "The side pane can't show here: open a session first.")
  const was = !!toolShown(session)
  const want = typeof open === 'boolean' ? open : !was
  // As the pane's button: it opens with the tool it had.
  if (want && !was) togglePane(session, usual)
  else if (!want && was) closePane(session)
  const now = !!toolShown(session)
  if (now !== want) return refuse('failed', "The side pane can't show here: open a session first.")
  return { ok: { open: now, changed: now !== was } }
}

function read(): Reply {
  const session = sessionOf(useNavigation.getState().route)
  return { ok: { view: view(), side_pane: !!session && !!toolShown(session), sidebar: useSettings.getState().sidebar } }
}

/** A setting this app does not keep is listed as such, so that `setting.get` with no key still answers the rest. */
function readSettings({ keys }: Args): Reply {
  const settings = (Array.isArray(keys) ? keys : []).filter((key): key is string => typeof key === 'string').map((key) => {
    const value = Object.hasOwn(SETTINGS, key) ? SETTINGS[key]!.get() : undefined
    return value === undefined ? { key, unsupported: true } : { key, value }
  })
  return { ok: { settings } }
}

const COMMANDS: Record<string, (args: Args) => Reply | Promise<Reply>> = {
  read,
  read_settings: readSettings,
  set_setting: setSetting,
  open_settings: openSettings,
  open_session: openSession,
  side_pane: sidePane,
  // The workspace has no layout that a theme arranges here yet.
  theme_layout: () => unsupported('layout.theme'),
  fold_projects: () => unsupported('project.fold'),
  create_project: () => unsupported('project.create'),
  link_folder: () => unsupported('project.link_folder'),
  unlink_folder: () => unsupported('project.unlink_folder'),
  // A preview the person keeps or discards (./preview.ts). The answer never waits for them.
  propose_interface: ({ change, why }) => ({ ok: interfaces.propose(change, typeof why === 'string' ? why : '') }),
  read_interface: () => ({ ok: interfaces.read() }),
  undo_interface: ({ change_id: id }) => {
    if (typeof id !== 'string' || !id) return refuse('bad_input', 'change_id is the change propose_interface showed.')
    return { ok: { change_id: id, changed: interfaces.undo(id) } }
  },
}

/** The answer to window command `command`. Never throws, and never waits for the person. */
export async function answer(command: string, args: unknown): Promise<Reply> {
  const run = Object.hasOwn(COMMANDS, command) ? COMMANDS[command] : undefined
  if (!run) return refuse('unsupported', `The Nexus app for Electron has no window command ${command}. It may be newer than this app: ask the person to update Nexus.`)
  try {
    return await run(typeof args === 'object' && args !== null ? (args as Args) : {})
  } catch (error) {
    return refuse('failed', error instanceof Error ? error.message : String(error))
  }
}
