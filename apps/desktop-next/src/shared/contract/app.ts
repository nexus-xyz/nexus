import type { Cue } from '../cue'
import type { ErrorSeen } from '../errorReport'
import type { SetupFound } from './setup'
import type { Note } from '../pdfNotes'
import type { ServerNotice } from '../serverNotice'
import type { FilmApi, FilmEvents } from './film'
import type { ContactsApi } from './contacts'
import type { MicrophoneApi } from './microphone'
import type { DesktopApi, DesktopEvents } from './desktop'
import type { WebApi, WebEvents } from './web'

// Calls that only touch the OS. They go to the main process over ipcRenderer.invoke, never to the host. Every
// method name starts with `app.`: the preload routes by that prefix.

export type Theme = 'system' | 'light' | 'dark'

export interface PdfCacheEntry {
  key: string
  part: 'index' | 'marks' | 'words' | 'alias' | `page-${number}-${number}-${'light' | 'dark' | 'sepia'}`
  version: number
}

export interface AppInfo {
  version: string
  packaged: boolean
  /** The computer's system and its version: `linux 6.8`. */
  system: string
  /** False when an administrator turned off saving on this computer (`AllowLocalCache`). */
  localSaving?: boolean
  /** False when an administrator turned off hooks (`HooksEnabled`). */
  hooks?: boolean
  /** What an administrator set: the organization this computer is for (id or slug), and whether it may switch. */
  organization?: { pinned?: string; switching: boolean }
}

export interface CrashSeen {
  /** What goes to Nexus without a question while error reports are on. */
  seen?: ErrorSeen
  name: string
  message: string
  occurredAt: string
  appVersion: string
}
/** The sessions whose agents an update stopped, and the version that stopped them. */
export interface Resumable {
  version: string
  sessions: { id: string; title: string; project: string | null }[]
}

/** How the app looked whose place this one took. Only what the person had set. */
export type EarlierLook = Partial<{ theme: 'light' | 'dark'; zoom: number; reduceMotion: boolean; pinPrompt: boolean; team: boolean }>

export interface AppApi extends DesktopApi, ContactsApi, MicrophoneApi, WebApi, FilmApi {
  'app.info': { params: void; result: AppInfo }
  /** Null: the person picked nothing. Empty: the folder is not one of these repositories. */
  'app.pickProjectFolder': { params: { repositories: string[] }; result: string | null }
  /** Null: the person picked nothing. */
  'app.pickFolder': { params: void; result: string | null }
  /** Where the background service writes a Markdown file. The system asks before one is replaced. Null: the person closed the dialog. */
  'app.pickSave': { params: { name: string }; result: string | null }
  /** Claude Code, Cursor and Codex setups on this computer, and in `project` when given. */
  'app.scanSetup': { params: { project?: string }; result: SetupFound[] }
  /** The folder that sessions with no project work in (`~/nexus`), made when missing. */
  'app.emptyWorkspace': { params: void; result: string }
  'app.openExternal': { params: { url: string }; result: void }
  /** The person is done in their browser: this window comes to the front. */
  'app.comeForward': { params: void; result: void }
  /** A picture from the web, as an address that the page may show. Null: there is none. It asks that address, so for a picture in an answer the person presses first. */
  'app.picture': { params: { url: string }; result: string | null }
  'app.showInFolder': { params: { path: string }; result: void }
  /** The folder in the first installed editor. */
  'app.openInEditor': { params: { path: string; line?: number }; result: void }
  /** A document or a picture, in the system's app for it. */
  'app.openFile': { params: { path: string }; result: void }
  /** `address`: the view it opens on, such as `/session/th_1`. */
  'app.newWindow': { params: { address?: string } | void; result: void }
  'app.setTheme': { params: { theme: Theme }; result: void }
  /** Whether the desktop, blurred, shows through this window. */
  'app.setGlass': { params: { through: boolean }; result: void }
  /** "Reopen normally": the default interface ends for the whole run, and every window that has it loads again. */
  'app.leaveDefaultInterface': { params: void; result: void }
  /** "Restore default interface", from any window: every open window gets `app.restoreDefaultInterface`, this one too. */
  'app.restoreDefaultInterface': { params: void; result: void }
  /** "Download": a text file, where the person says. False: they closed the dialog. */
  'app.saveText': { params: { name: string; text: string }; result: boolean }
  /** `data` is base64. As `app.saveText`, for a picture. */
  'app.saveImage': { params: { name: string; data: string }; result: boolean }
  /** Lets the person press a part of the open artifact at this address, to comment on it. False: it can't be done there. */
  'app.pointInPage': { params: { url: string }; result: boolean }
  /** The app is about to frame an artifact at this address: the window may reach its origin. False: it is no artifact's address. A browser keeps its own rules, so it has none. */
  'app.desktop.allowFrame': { params: { url: string }; result: boolean }
  /** The crash of the run before, once. */
  /** Plays a soft sound the computer's own way, or not at all where the person turned such sounds off. False: the page plays it. */
  'app.cue': { params: { cue: Cue }; result: boolean }
  'app.takeCrash': { params: void; result: CrashSeen | null }
  /** What broke in main and in the host since the last call. Whoever asks first has them. */
  'app.takeErrors': { params: void; result: ErrorSeen[] }
  /** What the person chose for error reports in today's app on this computer. Null: nothing. */
  'app.earlierReports': { params: void; result: boolean | null }
  /** What an update stopped, once, after it was installed. */
  'app.takeResumable': { params: void; result: Resumable | null }
  'app.takeEarlierLook': { params: void; result: EarlierLook | null }
  /** The notice in the downloads bucket, as this build shows it. */
  'app.serverNotice': { params: void; result: ServerNotice | null }
  /** `data` is base64. A file of any kind, such as one posted in a channel. */
  'app.saveFile': { params: { name: string; data: string }; result: boolean }
  /** Puts what the page stored on the disk now. By itself Chromium does that seconds later, and a kill loses it. */
  'app.keepStorage': { params: void; result: void }
  /**
   * The bytes of the files of messages that are not sent yet, so that they are there after a reload. `scope` names the
   * person and organization: one never reads another's. False: they could not be kept.
   */
  'app.draftFile.keep': { params: { scope: string; id: string; data: ArrayBuffer }; result: boolean }
  'app.draftFile.read': { params: { scope: string; id: string }; result: ArrayBuffer | null }
  'app.draftFile.drop': { params: { scope: string; id: string }; result: void }
  /** A HEIC or HEIF picture as a JPEG, which the page can show and agents can read. Null: this computer can't read it. */
  'app.jpegOf': { params: { data: ArrayBuffer }; result: ArrayBuffer | null }
  /** One picture at a time, with dimensions in points. On the last page, ready means every picture decoded.
   * Only finish shows the system dialog. Cancel discards the job until then. */
  'app.pdf.print': {
    params: { id: string; kind: 'page'; name: string; page: number; pages: number; width: number; height: number; data: Uint8Array } | { id: string; kind: 'finish' | 'cancel' }
    result: 'ready' | 'printed' | 'canceled' | 'failed'
  }
  /** Recomputable data for one PDF, keyed by its bytes and the reader's format version. */
  'app.pdf.cacheGet': { params: PdfCacheEntry; result: Uint8Array | null }
  'app.pdf.cachePut': { params: PdfCacheEntry & { bytes: Uint8Array }; result: void }
  /** Where a PDF was read, as today's app keeps it too (`pdf-reading.json`). `file`: its path on this computer. Unchecked: the file can hold anything. */
  'app.pdf.reading': { params: { file: string }; result: unknown }
  'app.pdf.keepReading': { params: { file: string; reading: object }; result: void }
  /** The notes in a PDF, by the hash of its bytes (`key`, features/pdf/read/key.ts). `carried`: they were made in the file as it was before. */
  'app.pdf.notes': { params: { key: string; id?: string; file: string }; result: { notes: Note[]; carried: boolean; damaged?: true } }
  /** False: they are here only for as long as the app is open. 'notes-only': they are saved, but not yet in the list that finds them when the file changes. */
  'app.pdf.keepNotes': { params: { key: string; id?: string; file: string; notes: readonly Note[] }; result: boolean | 'notes-only' }
  /** Which marks of other apps in a PDF were imported (their ids), and whether the person wanted none, as today's app keeps it. */
  'app.pdf.imports': { params: { key: string }; result: { imported: string[]; notNow: boolean } }
  'app.pdf.keepImports': { params: { key: string; imported: readonly string[]; notNow: boolean }; result: void }
  /** Drops what is older than an hour and no draft names (`keep`), such as of a session that is gone. */
  'app.draftFile.sweep': { params: { scope: string; keep: string[] }; result: void }
}

export interface AppEvents extends DesktopEvents, WebEvents, FilmEvents {
  /** Something broke in main or in the host: `app.takeErrors` has it. */
  'app.errorSeen': null
  /** The computer woke from sleep. */
  'app.woke': null
  /** An item of the app menu: the id of the command to run (models/registry, `defineCommand`). */
  'app.menu': string
  /** Put this window's layout, colors and background back to the default (models/interface.ts, `restoreHere`). */
  'app.restoreDefaultInterface': null
}
