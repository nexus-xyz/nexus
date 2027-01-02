import { botKey } from '@shared/botNews'
import type { DesktopState, OpenRequest, PrefsChange } from '@shared/contract'
import type { NexusLink } from '@shared/links'
import { call, on, platform } from '@/services/platform'
import { routeOf, showRoute, useNavigation } from './navigation'
import { failed, notify } from './notices'
import { commands } from './registry'
import { saveAll } from './leaving'
import { holdAll } from './sessions/outbox'
import { sessionOf } from './sessions/sidebar'
import { surface } from './surface'
import { deviceStore } from './scope'

// What the installed app has beyond its pages (src/main): its settings that hold with no window open, and what a
// notification, the tray or a link asks this window to do. In a browser the state stays null.

export const useDesktop = deviceStore<{ state: DesktopState | null }>(() => ({ state: null }))
const take = (state: DesktopState) => useDesktop.setState({ state })

/** Changes a setting of this computer. Answers whether it holds. */
export const setPrefs = (change: PrefsChange): Promise<boolean> =>
  call('app.desktop.setPrefs', change).then(
    (state) => (take(state), true),
    (error: Error) => {
      failed("Couldn't change the setting")(plain(error))
      return false
    },
  )
/** Electron puts the name of the call before main's own words. */
export const plain = (error: unknown) => new Error(String(error instanceof Error ? error.message : error).replace(/^Error invoking remote method '[^']*': (Error: )?/, ''))

type LinkOpener = (link: NexusLink) => void
let openLink: LinkOpener = () => {}
/** features/links opens them. */
export const onLink = (opener: LinkOpener) => void (openLink = opener)

export function doRequest(request: OpenRequest) {
  if (request.kind === 'notice') {
    const { title, description, path } = request
    return notify(title, { description, action: path ? { label: 'Open', run: () => open(path) } : undefined })
  }
  if (request.kind === 'link') return openLink(request.link)
  if (request.kind === 'command') {
    const command = commands.get(request.command)
    if (command && command.when?.() !== false) command.run()
    return
  }
  open(request.path)
}
function open(path: string) {
  const route = routeOf(path)
  if (route) showRoute(route)
}

export function startDesktop() {
  if (!platform().has.desktop) return
  void call('app.desktop.state').then(take)
  on('app.desktop.changed', take)
  if (surface !== 'app') return
  on('app.desktop.open', doRequest)
  on('app.desktop.stopping', () => void holdAll().finally(() => call('app.desktop.held')))
  on('app.desktop.saving', ({ id }) => void saveAll().catch(() => 1).then((failed) => call('app.desktop.saved', { id, failed })))
  void call('app.desktop.ready').then((waiting) => waiting.forEach(doRequest))
  let told: string | null | undefined
  const tell = () => {
    const { route } = useNavigation.getState()
    // A bot's page stands where a session does: no notification tells of the bot while the person looks at it.
    const session = sessionOf(route) ?? (route.name === 'bot' ? botKey(route.params.bot) : null)
    if (session !== told) void call('app.desktop.showing', { session: (told = session) })
  }
  tell()
  useNavigation.subscribe(tell)
  // Coming back to the window is also a look at its session.
  window.addEventListener('focus', () => ((told = undefined), tell()))
}
