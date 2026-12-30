import { session, type WebContents, type WebPreferences } from 'electron'
import { randomUUID } from 'node:crypto'
import type { FilmBuilt } from '@shared/film/messages'
import type { KeptFiles } from './film'
import { answer } from './scheme'
import { permitted, remote } from './remote'

export interface Files {
  kept?: KeptFiles
  used?(revision: string, path: string): void
  folder: string
  cache: string
  preload: string
  script: string
}

export function partition(files: Files, built: FilmBuilt) {
  const name = 'film-' + randomUUID()
  const own = session.fromPartition(name, { cache: false })
  const origin = 'film://' + name
  let source = { ...files, origin, built }
  const closed = new AbortController()
  own.setPermissionRequestHandler((_contents, _permission, done) => done(false))
  own.setPermissionCheckHandler(() => false)
  own.setDevicePermissionHandler(() => false)
  own.setDisplayMediaRequestHandler((_request, done) => done(null))
  const deny = (event: Electron.Event) => event.preventDefault()
  own.on('will-download', deny)
  own.webRequest.onBeforeRequest(({ method, url, resourceType }, done) => {
    done({ cancel: closed.signal.aborted || !permitted(origin, method, url, resourceType) })
  })
  own.protocol.handle('film', (request) => answer(source, request, closed.signal))
  own.protocol.handle('https', (request) => remote(request, closed.signal))
  const preferences: WebPreferences = {
    session: own, preload: files.preload, sandbox: true, contextIsolation: true, nodeIntegration: false,
    nodeIntegrationInSubFrames: false, nodeIntegrationInWorker: false, webSecurity: true, webviewTag: false,
    allowRunningInsecureContent: false, navigateOnDragDrop: false, disableDialogs: true, spellcheck: false,
  }
  return {
    url: origin + '/',
    kept: files.kept,
    select(next: FilmBuilt, from: Files) {
      // An in-flight request still belongs to the previous draw.
      source = { ...from, origin, built: next }
    },
    preferences,
    secure(contents: WebContents) {
      contents.setWindowOpenHandler(() => ({ action: 'deny' }))
      contents.setWebRTCIPHandlingPolicy('disable_non_proxied_udp')
      contents.on('will-navigate', deny)
      contents.on('will-frame-navigate', deny)
      contents.on('will-redirect', deny)
      contents.on('will-attach-webview', deny)
    },
    close() {
      closed.abort()
      own.protocol.unhandle('film')
      own.protocol.unhandle('https')
      own.webRequest.onBeforeRequest(null)
      own.off('will-download', deny)
      void own.clearStorageData().catch(() => {})
    },
  }
}
