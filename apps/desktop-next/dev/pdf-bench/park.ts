import { execFileSync } from 'node:child_process'
import { setTimeout as sleep } from 'node:timers/promises'
import { app, WebContentsView, type BrowserWindow, type Rectangle } from 'electron'
import type { Job } from './job'
import { footprintMB } from './measure'
import { targetSpot, changedFraction, delta, footprint, passes } from './parkData'

const REST_MS = 2000
const PARK_MS = 8000
const painted = 'new Promise(done => requestAnimationFrame(() => requestAnimationFrame(() => done(true))))'

function sample() {
  return footprint(app.getAppMetrics().map(({ pid, type }) => {
    let mb = null
    try {
      mb = footprintMB(execFileSync('/usr/bin/footprint', ['-p', String(pid)], { encoding: 'utf8', timeout: 60_000 }))
    } catch {
      // A process can exit between listing it and reading its footprint.
    }
    return { pid, type, mb }
  }))
}

export async function runPark(win: BrowserWindow, base: string, job: Job, pane: Rectangle) {
  if (job.host !== 'iframe' && job.host !== 'view') throw new Error('Unknown park host')
  const shell = win.webContents
  const run = (script: string) => shell.executeJavaScript(script)
  const origin = new URL(base.replace('127.0.0.1', 'localhost')).origin
  let view: WebContentsView | undefined
  function closeView() {
    if (!view) return
    if (!win.isDestroyed()) win.contentView.removeChildView(view)
    if (!view.webContents.isDestroyed()) view.webContents.close()
    view = undefined
  }
  win.once('closed', closeView)

  async function open(resume?: Job['resume']) {
    const url = new URL(base)
    if (job.host === 'iframe') url.hostname = 'localhost'
    url.searchParams.set('job', JSON.stringify({ ...job, resume }))
    if (job.host === 'iframe') {
      await run(`new Promise(resolve => {
        const frame = document.createElement('iframe')
        frame.onload = () => resolve(true)
        frame.src = ${JSON.stringify(url.href)}
        document.body.prepend(frame)
      })`)
    } else {
      view = new WebContentsView({ webPreferences: { sandbox: true, contextIsolation: true, backgroundThrottling: false } })
      view.setBounds(pane)
      if (resume) view.setVisible(false)
      win.contentView.addChildView(view)
      await view.webContents.loadURL(url.href)
    }
    const frame = view?.webContents.mainFrame ?? shell.mainFrame.frames[0]
    if (!frame || frame.osProcessId === shell.getOSProcessId()) throw new Error('Reader did not get its own process')
    targetSpot(await frame.executeJavaScript('window.ready'))
    return frame
  }

  async function capture() {
    const image = await (view?.webContents ?? shell).capturePage(pane, { stayHidden: true })
    if (image.isEmpty()) throw new Error('Empty pane capture')
    return image
  }

  await win.loadURL(base + 'shell')
  const ratio = await run(`
    window.showBitmap = bitmap => {
      const canvas = document.querySelector('canvas')
      canvas.width = bitmap.width
      canvas.height = bitmap.height
      canvas.getContext('bitmaprenderer').transferFromImageBitmap(bitmap)
    }
    devicePixelRatio
  `)
  await run(painted)
  // Force the blank pane through the compositor before taking the baseline.
  await capture()
  await sleep(REST_MS)
  const blank = sample()
  const host = await open()
  const pid = host.osProcessId
  await sleep(REST_MS)
  const live = sample()
  const spot = targetSpot(await host.executeJavaScript('currentSpot()'))
  if (view) {
    const png = (await capture()).toPNG().toString('base64')
    await run(`fetch('data:image/png;base64,${png}').then(r => r.blob()).then(b => createImageBitmap(b)).then(showBitmap)`)
    closeView()
  } else {
    await run(`window.received = new Promise(resolve => {
      const frame = document.querySelector('iframe')
      window.addEventListener('message', function receive(event) {
        if (event.origin !== ${JSON.stringify(origin)} || event.source !== frame.contentWindow || !(event.data instanceof ImageBitmap)) return
        window.removeEventListener('message', receive)
        showBitmap(event.data)
        resolve(true)
      })
    }); true`)
    await host.executeJavaScript('snapshot()')
    await run("received.then(() => document.querySelector('iframe').remove())")
  }
  await run(painted)
  await sleep(PARK_MS)
  const parked = sample()
  const exited = !parked.samples.some(p => p.pid === pid)
  const before = (await capture()).toBitmap()
  const start = await run(`new Promise(resolve => {
    const canvas = document.querySelector('canvas')
    canvas.addEventListener('pointerenter', () => resolve(performance.now()), { once: true })
    canvas.dispatchEvent(new PointerEvent('pointerenter'))
  })`)
  await open(spot)
  view?.setVisible(true)
  const wakeMs = await run(`new Promise(resolve => {
    document.querySelector('canvas').remove()
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now())))
  })`) - start
  const changed = changedFraction(before, (await capture()).toBitmap())
  closeView()
  const parkedMB = delta(blank.readerMB, parked.readerMB)
  return {
    blank, live, parked, ratio, spot, exited, wakeMs, changed, parkedMB,
    liveMB: delta(blank.readerMB, live.readerMB), parkedAllMB: delta(blank.allMB, parked.allMB),
    go: passes(parkedMB, wakeMs, changed, exited),
  }
}
