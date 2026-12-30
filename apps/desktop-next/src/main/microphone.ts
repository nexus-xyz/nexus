import { spawn } from 'node:child_process'
import { app, type IpcMainInvokeEvent, shell, systemPreferences, type WebContents } from 'electron'
import type { MicrophoneApi } from '@shared/contract/microphone'

// Who may use the microphone, and when. The app's page asks for it when the person starts to dictate or to call, and
// gives it back at the end. Outside of that time no page gets it, and no other page ever does: not a website in the
// Browser, not an artifact's frame (security.ts asks here for each request).

/** The pages that may use it now, by the id of their contents. */
const armed = new Set<number>()

export const mayHear = (contents: Pick<WebContents, 'id'> | null) => contents !== null && armed.has(contents.id)

/** Chromium's request, or its check. Sound only: a request for a camera beside it gets neither. */
export function onlySound({ mediaTypes, mediaType }: { mediaTypes?: readonly string[]; mediaType?: string }): boolean {
  return mediaTypes ? mediaTypes.length === 1 && mediaTypes[0] === 'audio' : mediaType === 'audio'
}

const watched = new WeakSet<WebContents>()
function arm(contents: WebContents) {
  armed.add(contents.id)
  if (watched.has(contents)) return
  watched.add(contents)
  const { id } = contents
  // A page that loads again starts without it.
  contents.on('did-start-navigation', ({ isMainFrame, isSameDocument }) => void (isMainFrame && !isSameDocument && armed.delete(id)))
  contents.on('render-process-gone', () => armed.delete(id))
  contents.once('destroyed', () => armed.delete(id))
}

/** What the system says. macOS gives silence, not an error, to an app the person refused: its answer is read first. */
async function systemAllows(): Promise<boolean> {
  if (process.platform === 'darwin') {
    const status = systemPreferences.getMediaAccessStatus('microphone')
    // A build that is not packaged has no text for the question, and the system would end it.
    return status === 'not-determined' && app.isPackaged ? systemPreferences.askForMediaAccess('microphone') : status === 'granted' || status === 'not-determined'
  }
  return process.platform !== 'win32' || systemPreferences.getMediaAccessStatus('microphone') !== 'denied'
}

/** The system's own pages. Fixed: nothing the page sends is in them. */
const PAGES = {
  darwin: { sound: 'x-apple.systempreferences:com.apple.preference.sound?input', privacy: 'x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone' },
  win32: { sound: 'ms-settings:sound', privacy: 'ms-settings:privacy-microphone' },
} as const

/** Linux has no address for them: the desktop's own first, then the mixers most systems have. */
export function mixers(desktop: string): [string, string[]][] {
  const kde: [string, string[]] = ['systemsettings', ['kcm_pulseaudio']]
  const gnome: [string, string[]] = ['gnome-control-center', ['sound']]
  const own = /kde/i.test(desktop) ? [kde] : /gnome|unity|cinnamon/i.test(desktop) ? [gnome] : []
  return [...own, ['pavucontrol', ['--tab=4']], ...[kde, gnome].filter((one) => !own.includes(one))]
}
const starts = (command: string, args: string[]) =>
  new Promise<boolean>((resolve) => {
    const child = spawn(command, args, { detached: true, stdio: 'ignore' })
    child.once('error', () => resolve(false))
    child.once('spawn', () => (child.unref(), resolve(true)))
  })

async function openSettings(page: unknown): Promise<boolean> {
  const which = page === 'privacy' ? 'privacy' : 'sound'
  const pages = process.platform === 'darwin' || process.platform === 'win32' ? PAGES[process.platform] : undefined
  if (pages)
    return shell.openExternal(pages[which]).then(
      () => true,
      () => false,
    )
  for (const [command, args] of mixers(process.env.XDG_CURRENT_DESKTOP ?? '')) if (await starts(command, args)) return true
  return false
}

const canTouch = () => process.platform === 'darwin' && systemPreferences.canPromptTouchID()

type Handlers = { [M in keyof MicrophoneApi]: (params: MicrophoneApi[M]['params'], event: IpcMainInvokeEvent) => Promise<MicrophoneApi[M]['result']> | MicrophoneApi[M]['result'] }

export const microphoneHandlers: Handlers = {
  'app.microphone.ask': async ({ list }, { sender }) => {
    if (list !== true && !(await systemAllows())) return false
    if (sender.isDestroyed()) return false
    arm(sender)
    return true
  },
  'app.microphone.done': (_params, { sender }) => void armed.delete(sender.id),
  'app.microphone.settings': ({ page }) => openSettings(page),
  'app.microphone.touchId': canTouch,
  'app.microphone.confirm': async () => {
    if (!canTouch()) return false
    return systemPreferences.promptTouchID('approve what the agent asks to do').then(
      () => true,
      () => false,
    )
  },
}
