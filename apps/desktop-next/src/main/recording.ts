import { app, dialog, Menu, shell, type WebContents } from 'electron'
import { createWriteStream, existsSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { Readable } from 'node:stream'
import { pipeline } from 'node:stream/promises'
import { createGzip } from 'node:zlib'
import { log } from './log'
import { cleaned } from './recording-rules'
import { frontWindow } from './windows'

// Help › Record Performance. Chromium notes what each process of the app works on, and a file of it goes to Downloads,
// for whoever looks into why the app is slow. What may be in the file: ./recording-rules.ts. Nothing is sent anywhere.

const SECONDS = 30
/** The first picture, and what comes in after it. */
const START_SECONDS = 20
const TRACED = {
  transferMode: 'ReportEvents',
  traceConfig: {
    recordMode: 'recordUntilFull',
    traceBufferSizeInKb: 200_000,
    includedCategories: ['toplevel', 'devtools.timeline', 'v8', 'disabled-by-default-v8.cpu_profiler', '__metadata'],
    excludedCategories: ['*'],
  },
}

let end: (() => void) | undefined
/** There: the next start is recorded. */
const mark = () => join(app.getPath('userData'), 'record-next-start')

/** The menu says that it records, and offers to end it. */
function show(on: boolean) {
  const menu = Menu.getApplicationMenu()
  const [now, stop] = [menu?.getMenuItemById('record'), menu?.getMenuItemById('record-stop')]
  if (now) now.visible = !on
  if (stop) stop.visible = on
}

/** How the addresses of our own files begin. */
const own = () => ['app://nexus/', 'node:', `file://${app.getAppPath()}`, app.getAppPath()]

/**
 * Records all processes of the app for `seconds`, or until `stopRecording`. Answers the file, which has only what may be
 * in it. Through a page's own tools and not `contentTracing`: that one writes a file with everything, in a form of its
 * own. These answer the events, so what may not be kept never reaches the disk.
 */
async function record(page: WebContents, seconds: number): Promise<string | undefined> {
  if (end) return undefined
  const over = new Promise<void>((done) => (end = done))
  const lines: string[] = []
  const from = own()
  const tools = page.debugger
  let [whole, lost] = [() => {}, (_: Error) => {}]
  const all = new Promise<void>((resolve, reject) => ([whole, lost] = [resolve, reject]))
  // Heard below. A window that closes earlier is no error that nobody took.
  all.catch(() => {})
  const hear = (_event: unknown, method: string, params: { value?: object[] }) => {
    if (method === 'Tracing.tracingComplete') whole()
    if (method !== 'Tracing.dataCollected') return
    for (const event of params.value ?? []) {
      const clean = cleaned(event as Record<string, unknown>, from)
      if (clean) lines.push(JSON.stringify(clean))
    }
  }
  const gone = () => {
    lost(new Error('The window closed.'))
    end?.()
  }
  try {
    tools.attach('1.3')
    tools.on('message', hear)
    tools.on('detach', gone)
    await tools.sendCommand('Tracing.start', TRACED)
    show(true)
    const timer = setTimeout(() => end?.(), seconds * 1_000)
    await over
    clearTimeout(timer)
    if (tools.isAttached()) await tools.sendCommand('Tracing.end')
    await all
  } finally {
    end = undefined
    show(false)
    tools.off('message', hear)
    tools.off('detach', gone)
    if (!page.isDestroyed() && tools.isAttached()) tools.detach()
  }
  const file = join(app.getPath('downloads'), `Nexus performance ${new Date().toISOString().slice(0, 19).replace('T', ' ').replaceAll(':', '.')}.json.gz`)
  function* text() {
    yield '{"traceEvents":[\n'
    for (const [at, line] of lines.entries()) yield at ? `,\n${line}` : line
    yield '\n]}\n'
  }
  await pipeline(Readable.from(text()), createGzip(), createWriteStream(file, { mode: 0o600 }))
  return file
}
export const stopRecording = () => end?.()

async function recordAndShow(page: WebContents | undefined, seconds: number) {
  try {
    if (!page) return
    const file = await record(page, seconds)
    if (!file) return
    log('info', 'recorded the performance')
    shell.showItemInFolder(file)
  } catch (error) {
    log('warn', `the recording failed: ${(error as Error).name}`)
    void dialog.showMessageBox({ type: 'error', message: "Couldn't record the performance", detail: 'Try again. If it still fails, send us feedback from the Help menu.' })
  }
}

export const recordNow = () => void recordAndShow(frontWindow()?.webContents, SECONDS)

/** The next start alone is recorded, from its first window on. */
export async function recordStart(restart: () => void) {
  const { response } = await dialog.showMessageBox({
    type: 'question',
    message: 'Record how Nexus starts?',
    detail: `Nexus restarts and records its first ${START_SECONDS} seconds. The file goes to your Downloads folder. It has timings and no text, names or addresses of yours.`,
    buttons: ['Restart and Record', 'Record the Next Start', 'Cancel'],
    defaultId: 0,
    cancelId: 2,
    noLink: true,
  })
  if (response === 2) return
  writeFileSync(mark(), '')
  if (response === 0) restart()
}

/** Call it with the first window, before its page is there. */
export function recordThisStart(page: WebContents) {
  if (!existsSync(mark())) return
  // Before anything can fail: it is for one start.
  rmSync(mark(), { force: true })
  void recordAndShow(page, START_SECONDS)
}
