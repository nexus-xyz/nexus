import { app, autoUpdater as squirrel, dialog } from 'electron'
import { fetchOutside } from './artifactNet'
import type { AppUpdater, NsisUpdater, UpdateInfo } from 'electron-updater'
import { readFileSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { join } from 'node:path'
import type { UpdateState } from '@shared/contract'
import { log } from './log'
import { onPrefs, prefs } from './prefs'
import { quit } from './quit'
import { rememberAgents } from './leftovers'
import { localAtWork } from './news'
import { openOutside } from './security'
import { notSigned } from './signature'
import { type Channel, debIn, type Feed, newerFeed, notOurs, replacesOf, type Source, sourceOf } from './updateSource'

// Updates, with electron-updater. It checks the download against the hash of the feed. Whose it is, on a Mac the system
// asks of the app's own signature. On Windows and Linux ./signature.ts asks before the download may be installed, also
// at the next quit, and on Windows ./updateSource.ts asks the system too once we have a certificate there.
// How a release gets there: docs/RELEASE.md.

const FIRST = 20_000
const EVERY = 4 * 3_600_000

const packageJson = () => {
  try {
    return JSON.parse(readFileSync(join(app.getAppPath(), 'package.json'), 'utf8')) as unknown
  } catch {
    return null
  }
}
/** No trial has it: neither one from the source nor one that nobody released. */
export const replaces = () => (app.isPackaged ? replacesOf(packageJson()) : null)
/** Whether a release was made of it, with our signature: only such a build has an address for updates. */
export const signed = () => app.isPackaged && sourceOf(packageJson()) !== null
let found: Source | null | undefined
/** Only a build that is not packaged can be pointed somewhere else. */
function source(): Source | null {
  if (found !== undefined) return found
  const dev = app.isPackaged ? undefined : process.env.NEXUS_ELECTRON_UPDATE_URL
  const at = (name: Channel) => ({ feed: `${dev!.replace(/\/$/, '')}/${name}`, keys: [process.env.NEXUS_ELECTRON_UPDATE_KEY ?? ''] })
  return (found = dev ? { channels: { stable: at('stable'), beta: at('beta') } } : app.isPackaged ? sourceOf(packageJson()) : null)
}
export const updateChannels = () => Object.keys(source()?.channels ?? {}) as Channel[]
/** The person's choice, where this build has it. */
const channel = () => {
  const all = updateChannels()
  return all.find((one) => one === prefs().updates.channel) ?? all[0]!
}
/** The feed that the last look was in: its keys check what came from there. */
let looksIn: Channel | undefined
const feed = () => source()!.channels[looksIn ?? channel()]!

/** What the updater reads there. */
const FILE = `latest${process.platform === 'darwin' ? '-mac' : process.platform === 'linux' ? '-linux' : ''}.yml`
async function whereToLook(): Promise<Channel> {
  const { stable, beta } = source()!.channels
  if (channel() === 'stable' || !stable || !beta) return channel()
  const read = async ({ feed }: Feed) => {
    const answer = await fetchOutside(`${feed}/${FILE}`, { cache: 'no-store', signal: AbortSignal.timeout(20_000) })
    return answer.ok ? answer.text() : null
  }
  return newerFeed(...((await Promise.all([stable, beta].map((one) => read(one).catch(() => null)))) as [string | null, string | null]))
}

/** A .deb belongs to the system: installing one takes the administrator's password each time. So the person gets the file. */
export const updatesByHand = process.platform === 'linux' && !process.env.APPIMAGE
let deb: string | null = null

let state: UpdateState = { phase: 'off' }
let checkedAt: number | null = null
let updater: AppUpdater | undefined
/** The windows are gone and the installer was asked to start. */
let installing = false
let tell = () => {}
export const updateState = () => state
const move = (next: UpdateState) => {
  state = next
  tell()
}

/** The feed's words: Markdown, or a list by version. */
export function notesOf({ releaseNotes }: Pick<UpdateInfo, 'releaseNotes'>): string | null {
  const notes = Array.isArray(releaseNotes) ? releaseNotes.map(({ version, note }) => `## ${version}\n\n${note ?? ''}`).join('\n\n') : releaseNotes
  return notes?.trim().slice(0, 40_000) || null
}

function plain(error: Error & { code?: string }) {
  if (/ERR_INTERNET_DISCONNECTED|ENOTFOUND|ERR_NAME_NOT_RESOLVED|ECONNREFUSED|ERR_CONNECTION/.test(`${error.code} ${error.message}`)) return "Couldn't reach the update server. Check your connection, then try again."
  if (/sha512|checksum|signature|not signed/i.test(error.message)) return 'The download was damaged or not signed by Nexus, so it was deleted.'
  if (/404|Cannot find channel/i.test(error.message)) return 'This update channel has no version for this computer.'
  return "The update didn't work. Try again later."
}

async function load(): Promise<AppUpdater> {
  if (updater) return updater
  // It takes a while to load, and most starts do not need it.
  const { default: all } = await import('electron-updater')
  const made = (updater = updatesByHand ? new all.DebUpdater() : all.autoUpdater)
  made.logger = null
  made.autoDownload = !updatesByHand
  // Elsewhere only after our own check, below.
  made.autoInstallOnAppQuit = process.platform === 'darwin'
  made.allowDowngrade = false
  made.disableWebInstaller = true
  if (!app.isPackaged) made.forceDevUpdateConfig = true
  // The packager writes this file only when it publishes by itself. The updater wants it for the folder of its downloads.
  const config = join(app.getPath('userData'), 'app-update.yml')
  const publisher = process.platform === 'win32' ? source()!.publisher : undefined
  writeFileSync(config, `updaterCacheDirName: nexus-electron-updater\n${publisher ? `publisherName:\n  - ${JSON.stringify(publisher)}\n` : ''}`)
  made.updateConfigPath = config
  // The name comes from the app itself, not from that file, which other programs can write.
  if (publisher) (made as NsisUpdater).verifyUpdateCodeSignature = (_names, file) => notOurs(file, publisher)
  made.on('checking-for-update', () => move({ phase: 'checking' }))
  made.on('update-not-available', () => move({ phase: 'idle', checkedAt: (checkedAt = Date.now()) }))
  let version = ''
  made.on('update-available', (info) => {
    checkedAt = Date.now()
    version = info.version
    if (updatesByHand) {
      deb = debIn(info.files, feed().feed)
      return move(deb ? { phase: 'available', version, notes: notesOf(info) } : { phase: 'error', message: plain(new Error('404')), checkedAt })
    }
    move({ phase: 'downloading', version, percent: 0 })
  })
  made.on('download-progress', ({ percent }) => move({ phase: 'downloading', version, percent: Math.round(percent) }))
  const ready = (info: UpdateInfo) => move({ phase: 'ready', version: info.version, notes: notesOf(info) })
  if (process.platform === 'darwin') {
    // Here the download is not checked yet: the system does that next, and says so by itself.
    let info: UpdateInfo | undefined
    made.on('update-downloaded', (got) => (info = got))
    squirrel.on('update-downloaded', () => info && ready(info))
  } else {
    made.on('update-downloaded', (info) => {
      const { keys } = feed()
      void notSigned(info.downloadedFile, info.version, info.files, keys).then(async (why) => {
        if (why) {
          await rm(info.downloadedFile, { force: true }).catch(() => {})
          return void made.emit('error', new Error(`${info.version} is not signed by Nexus: ${why}`))
        }
        // From here on quitting installs it too. The updater asked for that before, and got a no.
        made.autoInstallOnAppQuit = true
        ;(made as unknown as { addQuitHandler(): void }).addQuitHandler()
        ready(info)
      })
    })
  }
  made.on('error', (error) => {
    log('warn', `updates: ${error.message.split('\n')[0]}`)
    // Too late to show it in a window: say it, and start the version there is.
    if (installing) {
      dialog.showErrorBox('Nexus', `Couldn't start the new version: ${error.message.split('\n')[0]}.`)
      app.relaunch()
      app.exit(0)
    }
    move({ phase: 'error', message: plain(error), checkedAt })
  })
  return made
}

export async function checkForUpdates() {
  if (state.phase === 'off' || state.phase === 'checking' || state.phase === 'downloading' || state.phase === 'ready') return
  const updater = await load()
  move({ phase: 'checking' })
  looksIn = await whereToLook()
  // The downloads server answers one range at a time.
  updater.setFeedURL({ provider: 'generic', url: feed().feed, useMultipleRangeRequest: false })
  // A refusal also comes as an `error` event, and so does a download that fails.
  const found = await updater.checkForUpdates().catch(() => null)
  found?.downloadPromise?.catch(() => {})
}
export async function restartToUpdate() {
  if (state.phase !== 'ready') return
  // Read before the question, which may stop them.
  const working = localAtWork().map(({ id, title, project }) => ({ id, title, project }))
  await quit((stopped) => {
    // Those that were let finish go on in the engine, which outlives the app.
    if (stopped) rememberAgents(working)
    installing = true
    updater!.quitAndInstall(true, true)
  })
}

export async function downloadUpdate() {
  if (state.phase === 'available' && deb) await openOutside(deb)
}

export function startUpdates(changed: () => void) {
  tell = changed
  if (!source()) return
  state = { phase: 'idle', checkedAt: null }
  const regularly = () => prefs().updates.automatic && void checkForUpdates()
  setTimeout(regularly, FIRST).unref()
  setInterval(regularly, EVERY).unref()
  onPrefs((now, before) => {
    if (now.updates.channel === before.updates.channel) return
    if (state.phase === 'idle' || state.phase === 'error' || state.phase === 'available') void checkForUpdates()
  })
}
