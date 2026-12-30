import { pdfOcr } from './pdfOcr'
import { matchesFolder } from './matchesFolder'
import { mkdir } from 'node:fs/promises'
import { app, BrowserWindow, dialog, ipcMain, nativeTheme, shell, type IpcMainInvokeEvent } from 'electron'
import { isAbsolute, join } from 'node:path'
import { DOCUMENT } from '@shared/documents'
import type { AppApi, AppMethod, DesktopState, FilmApi } from '@shared/contract'
import { creditNexus, creditsNexus } from './coAuthor'
import { playCue } from './cue'
import { isAway, openInEditor } from './editors'
import { earlierReports } from './earlierChoice'
import { takeErrors } from './errors'
import { draftFiles } from './draftFiles'
import { pdfCache } from './pdfCache'
import { jpegOf } from './heic'
import { pdfFiles } from './pdfFiles'
import { printPdf } from './pdfPrint'
import { claimLinks, ownsLinks } from './links'
import { log } from './log'
import { readChannel, seen, tellMessage, tellPull, tryNotification } from './notify'
import { changeShortcut, dropPanel, hidePanel, holdPanel, recordShortcut, shortcutError } from './panel'
import { picture } from './pictures'
import { pointIn } from './pointing'
import { policy } from './policy'
import { onPrefs, prefs, setPrefs } from './prefs'
import { quit } from './quit'
import { takeEarlierLook } from './earlier'
import { takeAgents, takeCrash } from './leftovers'
import { readServerNotice } from './serverNotice'
import { pickSave, saveFile, saveImage, saveText } from './save'
import { scanSetup } from './setupScan'
import { contactsHandlers } from './contacts'
import { microphoneHandlers } from './microphone'
import { openOutside, surfaceOf, type Surface } from './security'
import { called } from './stoodStill'
import { hasTray } from './tray'
import { checkForUpdates, downloadUpdate, restartToUpdate, updateChannels, updatesByHand, updateState } from './updates'
import { webHandlers } from './web'
import { ask, bringForward, held, newWindow, pageReady, pageWindows, sendAll, setGlass, showing, titleBarSymbols, unsaved } from './windows'
import { leaveDefaultInterface } from './defaultInterface'

// Main's side of the contract: the `app.*` calls (src/shared/contract/app.ts). One handler per method; a missing or
// mistyped handler is a type error. A handler checks what it gets: a page that was taken over sends anything.

export type Handlers<Method extends AppMethod = AppMethod> = {
  [M in Method]: (params: AppApi[M]['params'], event: IpcMainInvokeEvent) => Promise<AppApi[M]['result']> | AppApi[M]['result']
}

export const desktopState = (): DesktopState => ({ prefs: prefs(), tray: hasTray(), shortcutError: shortcutError(), links: ownsLinks(), update: updateState(), channels: updateChannels(), updatesByHand })
/** Every window shows the settings as they are now. */
export const tellState = () => sendAll('app.desktop.changed', desktopState())

/** An address inside the page, such as `/session/th_1`. */
const isPath = (path: unknown): path is string => typeof path === 'string' && path.length < 2_000 && /^\/(?![/\\])[^\t\r\n]*$/.test(path)

/** The pill has four buttons and the way back, and Ask Nexus has no Browser. */
const allowed = (surface: Surface, method: string) => (surface === 'pill' ? method === 'app.web.say' : surface !== 'panel' || !method.startsWith('app.web.'))

/** Today's app has its folder beside ours. */
let pdfFolder: Promise<ReturnType<typeof pdfFiles>> | undefined
const pdfs = () => (pdfFolder ??= policy().then(({ localSaving }) =>
  pdfFiles(app.getPath('userData'), join(app.getPath('appData'), 'nexus-desktop-gpui'), localSaving),
).catch((error: unknown) => {
  pdfFolder = undefined
  throw error
}))
let cache: Promise<ReturnType<typeof pdfCache>> | undefined
let recognize: ReturnType<typeof pdfOcr> | undefined
const cachedPdfs = () => (cache ??= policy().then(({ localSaving }) => pdfCache(join(app.getPath('userData'), 'pdf-cache'), undefined, localSaving)))
const drafts = () => draftFiles(join(app.getPath('userData'), 'draft-files'))

const handlers: Handlers<Exclude<AppMethod, keyof FilmApi>> = {
  ...webHandlers,
  ...microphoneHandlers,
  ...contactsHandlers,
  'app.keepStorage': (_params, { sender }) => sender.session.flushStorageData(),
  'app.leaveDefaultInterface': () => leaveDefaultInterface(pageWindows()),
  'app.restoreDefaultInterface': () => sendAll('app.restoreDefaultInterface', null),
  'app.draftFile.keep': ({ scope, id, data }) => drafts().keep(scope, id, data),
  'app.draftFile.read': ({ scope, id }) => drafts().read(scope, id),
  'app.draftFile.drop': ({ scope, id }) => drafts().drop(scope, id),
  'app.draftFile.sweep': ({ scope, keep }) => drafts().sweep(scope, keep),
  'app.jpegOf': ({ data }) => jpegOf(data),
  'app.pdf.picture': async ({ x, y, width, height }, { sender }) => {
    if (![x, y, width, height].every(Number.isSafeInteger) || x < 0 || y < 0 || width <= 0 || height <= 0 || width * height > 16_000_000) return null
    const zoom = sender.getZoomFactor()
    const dip = (n: number) => Math.round(n * zoom)
    const picture = await sender.capturePage({ x: dip(x), y: dip(y), width: dip(width), height: dip(height) }, { stayHidden: true })
    return picture.isEmpty() ? null : new Uint8Array(picture.toPNG())
  },
  'app.pdf.ocr': image => {
    const resources = app.isPackaged ? process.resourcesPath : join(app.getAppPath(), 'resources')
    return (recognize ??= pdfOcr(join(resources, 'bin', 'nexus-ocr')))(image)
  },
  'app.pdf.print': (params, { sender }) => {
    const run = () => printPdf(params, BrowserWindow.fromWebContents(sender))
    return params?.kind === 'finish' ? holdPanel(run) : run()
  },
  'app.pdf.cacheGet': async ({ key, part, version }) => (await cachedPdfs()).get(key, part, version),
  'app.pdf.cachePut': async ({ key, part, version, bytes }) => (await cachedPdfs()).put(key, part, version, bytes),
  'app.pdf.reading': async ({ file }) => (await pdfs()).reading(file),
  'app.pdf.keepReading': async ({ file, reading }) => (await pdfs()).keepReading(file, reading),
  'app.pdf.notes': async (of) => (await pdfs()).notes(of),
  'app.pdf.keepNotes': async ({ notes, ...of }) => (await pdfs()).keepNotes(of, notes),
  'app.pdf.imports': async ({ key }) => (await pdfs()).imports(key),
  'app.pdf.keepImports': async ({ key, ...rest }) => (await pdfs()).keepImports(key, rest),
  'app.info': async () => ({ version: app.getVersion(), packaged: app.isPackaged, system: `${process.platform} ${process.getSystemVersion()}`, ...(await policy()) }),
  'app.pickProjectFolder': async ({ repositories }, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    const options = { properties: ['openDirectory'] } satisfies Electron.OpenDialogOptions
    const { canceled, filePaths } = await holdPanel(() => (win ? dialog.showOpenDialog(win, options) : dialog.showOpenDialog(options)))
    const folder = filePaths[0]
    if (canceled || !folder) return null
    return (await matchesFolder(folder, repositories)) ? folder : ''
  },
  'app.pickFolder': async (_params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    const options = { properties: ['openDirectory', 'createDirectory'] } satisfies Electron.OpenDialogOptions
    const { canceled, filePaths } = await holdPanel(() => (win ? dialog.showOpenDialog(win, options) : dialog.showOpenDialog(options)))
    return canceled ? null : (filePaths[0] ?? null)
  },
  'app.pickSave': async (params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    return pickSave(params, app.getPath('downloads'), (options) => holdPanel(() => (win ? dialog.showSaveDialog(win, options) : dialog.showSaveDialog(options))))
  },
  'app.scanSetup': ({ project }) => scanSetup(app.getPath('home'), typeof project === 'string' && isAbsolute(project) ? project : undefined),
  'app.emptyWorkspace': async () => {
    const folder = join(app.getPath('home'), 'nexus-electron', 'workspace')
    await mkdir(folder, { recursive: true })
    return folder
  },
  'app.openExternal': ({ url }) => openOutside(url),
  'app.comeForward': (_params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    if (win) bringForward(win)
  },
  'app.picture': ({ url }) => picture(url),
  'app.showInFolder': ({ path }) => {
    if (typeof path !== 'string' || !isAbsolute(path)) return
    if (isAway(path)) throw new Error('This file is on another computer. Open it from your file manager.')
    shell.showItemInFolder(path)
  },
  'app.openFile': async ({ path }) => {
    // A path on another computer would send the person's Windows sign-in there.
    if (typeof path !== 'string' || !isAbsolute(path) || isAway(path) || !DOCUMENT.test(path))
      throw new Error('Open this file from your file manager. Nexus can only open documents and images.')
    const problem = await shell.openPath(path)
    if (problem) throw new Error(problem)
  },
  'app.openInEditor': async ({ path, line }) => {
    if (typeof path !== 'string' || !isAbsolute(path)) return
    if (isAway(path)) throw new Error('This file is on another computer. Open it from your editor.')
    await openInEditor(path, typeof line === 'number' && Number.isInteger(line) && line > 0 ? line : undefined)
  },
  'app.newWindow': (params) => {
    const address = params && typeof params.address === 'string' && params.address.startsWith('/') ? params.address : undefined
    void newWindow({ address })
  },
  'app.saveText': (params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    return saveText(params, app.getPath('downloads'), (options) => holdPanel(() => (win ? dialog.showSaveDialog(win, options) : dialog.showSaveDialog(options))))
  },
  'app.saveImage': (params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    return saveImage(params, app.getPath('downloads'), (options) => holdPanel(() => (win ? dialog.showSaveDialog(win, options) : dialog.showSaveDialog(options))))
  },
  'app.saveFile': (params, { sender }) => {
    const win = BrowserWindow.fromWebContents(sender)
    return saveFile(params, app.getPath('downloads'), (options) => holdPanel(() => (win ? dialog.showSaveDialog(win, options) : dialog.showSaveDialog(options))))
  },
  'app.pointInPage': ({ url }, { senderFrame }) => pointIn(senderFrame, url),
  'app.takeCrash': () => takeCrash(),
  'app.takeErrors': () => takeErrors(),
  'app.earlierReports': () => earlierReports(),
  'app.cue': (params) => playCue(params?.cue),
  'app.takeResumable': () => takeAgents(),
  'app.takeEarlierLook': () => takeEarlierLook(),
  'app.serverNotice': () => readServerNotice(),
  'app.setTheme': ({ theme }) => {
    if (theme !== 'system' && theme !== 'light' && theme !== 'dark') return
    nativeTheme.themeSource = theme
    titleBarSymbols()
  },
  'app.setGlass': ({ through }) => setGlass(through === true),
  'app.desktop.state': desktopState,
  'app.desktop.setPrefs': (change) => {
    if (typeof change !== 'object' || change === null) return desktopState()
    if (change.shortcut !== undefined && change.shortcut !== prefs().shortcut) changeShortcut(change.shortcut)
    setPrefs(change)
    return desktopState()
  },
  'app.desktop.ready': (_params, { sender }) => pageReady(sender),
  'app.desktop.unsaved': ({ count, kept }, { sender }) => unsaved(sender, typeof count === 'number' ? count : 0, kept === true),
  'app.desktop.held': (_params, { sender }) => held(sender),
  'app.desktop.showing': ({ session }, { sender }) => {
    showing(sender, typeof session === 'string' ? session : null)
    seen(session)
  },
  'app.desktop.recordShortcut': ({ on }) => recordShortcut(on === true),
  'app.desktop.openInApp': ({ path }) => {
    if (!isPath(path)) return
    ask({ kind: 'path', path })
    // The chat lives in the app's window from here on.
    dropPanel()
  },
  'app.desktop.claimLinks': ({ on }) => {
    claimLinks(on === true)
    tellState()
    return desktopState()
  },
  'app.desktop.coAuthor': async ({ on }) => ({ on: typeof on === 'boolean' ? await creditNexus(on) : await creditsNexus() }),
  'app.desktop.closePanel': hidePanel,
  'app.desktop.quit': async () => void (await quit()),
  'app.desktop.checkForUpdates': checkForUpdates,
  'app.desktop.restartToUpdate': restartToUpdate,
  'app.desktop.downloadUpdate': downloadUpdate,
  'app.desktop.tellPull': (params) => tellPull(params ?? ({} as Parameters<typeof tellPull>[0])),
  'app.desktop.tryNotification': () => ({ shown: tryNotification() }),
  'app.desktop.tellMessage': (params) => tellMessage(params ?? ({} as Parameters<typeof tellMessage>[0])),
  'app.desktop.readChannel': ({ channel }) => readChannel(String(channel)),
}

export function registerAppHandlers() {
  for (const [method, handler] of Object.entries(handlers)) {
    ipcMain.handle(method, (event, params: unknown) => {
      const surface = surfaceOf(event)
      if (surface === null || !allowed(surface, method)) {
        log('warn', `refused ${method} from a page that isn't the app's`)
        throw new Error('Not allowed.')
      }
      called()
      return (handler as (params: unknown, event: IpcMainInvokeEvent) => unknown)(params ?? {}, event)
    })
  }
  onPrefs(tellState)
}
