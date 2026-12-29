import { execFileSync } from 'node:child_process'
import { setTimeout as sleep } from 'node:timers/promises'
import { app, type BrowserWindow } from 'electron'
import type { Job } from './job'
import { footprintMB } from './measure'
import { targetSpot, delta, footprint, passes } from './parkData'

// The reader in a frame of another site, so in a process of its own: read, hand its view to the page around it as one
// picture, end, and come back. Nothing here takes a screenshot: after one, Chromium gives a frame that is made later in
// a window that is not shown one animation frame a second, and each wake would seem to take three.

const REST_MS = 2000
const PARK_MS = 8000
const IN_PLACE_MS = 18_000
/** Longer than any exit seen here. */
const EXIT_MS = 40_000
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

export async function runPark(win: BrowserWindow, base: string, job: Job) {
  const shell = win.webContents
  const run = (script: string) => shell.executeJavaScript(script)
  const other = new URL(base)
  other.hostname = 'localhost'

  async function open(resume?: Job['resume']) {
    const url = new URL(other)
    url.searchParams.set('job', JSON.stringify({ ...job, resume }))
    await run(`new Promise(resolve => {
      const frame = document.createElement('iframe')
      frame.onload = () => resolve(true)
      frame.src = ${JSON.stringify(url.href)}
      document.body.prepend(frame)
    })`)
    const frame = shell.mainFrame.frames[0]
    if (!frame || frame.osProcessId === shell.getOSProcessId()) throw new Error('Reader did not get its own process')
    targetSpot(await frame.executeJavaScript('window.ready'))
    return frame
  }
  type Host = Awaited<ReturnType<typeof open>>

  /** The frame's view as a picture, kept in the page around it as `window[name]`. */
  async function snapshot(host: Host, name: string) {
    await run(`window.received = new Promise(resolve => {
      const frame = document.querySelector('iframe')
      window.addEventListener('message', function receive(event) {
        if (event.origin !== ${JSON.stringify(other.origin)} || event.source !== frame.contentWindow || !(event.data instanceof ImageBitmap)) return
        window.removeEventListener('message', receive)
        window.${name} = event.data
        resolve(true)
      })
    }); true`)
    await host.executeJavaScript('snapshot()')
    await run('received')
  }

  await win.loadURL(base + 'shell')
  const ratio = await run('devicePixelRatio')
  await run(painted)
  await sleep(REST_MS)
  const blank = sample()
  if (job.inPlace) {
    await win.loadURL(`${base}?job=${encodeURIComponent(JSON.stringify(job))}`)
    const spot = targetSpot(await run('window.ready'))
    if (job.fling) await run('readThrough()')
    await sleep(REST_MS)
    const live = sample()
    await run('rest()')
    // As long as the other design waits for its process to end.
    await sleep(IN_PLACE_MS)
    const parked = sample()
    const wakeMs = await run('wake()')
    await run('end()')
    await sleep(IN_PLACE_MS)
    const closed = sample()
    return {
      blank, live, parked, closed, ratio, spot, wakeMs, parkedMB: delta(blank.readerMB, parked.readerMB),
      liveMB: delta(blank.readerMB, live.readerMB), closedMB: delta(blank.readerMB, closed.readerMB),
    }
  }
  const host = await open()
  const pid = host.osProcessId
  if (job.fling) await host.executeJavaScript('readThrough()')
  await sleep(REST_MS)
  const firstSteps = await host.executeJavaScript('steps()')
  const live = sample()
  const spot = targetSpot(await host.executeJavaScript('currentSpot()'))
  await snapshot(host, 'parkedView')
  await run(`{
    const canvas = document.querySelector('canvas')
    canvas.width = parkedView.width
    canvas.height = parkedView.height
    canvas.getContext('bitmaprenderer').transferFromImageBitmap(parkedView)
    document.querySelector('iframe').remove()
  }`)
  await run(painted)
  const left = performance.now()
  const here = () => app.getAppMetrics().some(p => p.pid === pid)
  while (here() && performance.now() - left < EXIT_MS) await sleep(100)
  const exitMs = performance.now() - left
  await sleep(PARK_MS)
  const parked = sample()
  const exited = !here()
  const start = await run(`new Promise(resolve => {
    const canvas = document.querySelector('canvas')
    canvas.addEventListener('pointerenter', () => resolve(performance.now()), { once: true })
    canvas.dispatchEvent(new PointerEvent('pointerenter'))
  })`)
  const again = await open(spot)
  const wakeMs = await run(`new Promise(resolve => {
    document.querySelector('canvas').style.visibility = 'hidden'
    requestAnimationFrame(() => requestAnimationFrame(() => resolve(performance.now())))
  })`) - start
  const wakeSteps = await again.executeJavaScript('steps()')
  await snapshot(again, 'wokenView')
  // Pixels of the parked picture that the live pages do not have.
  const changed = await run(`(async () => {
    const read = source => {
      const canvas = new OffscreenCanvas(source.width, source.height)
      const context = canvas.getContext('2d')
      context.drawImage(source, 0, 0)
      return new Uint32Array(context.getImageData(0, 0, canvas.width, canvas.height).data.buffer)
    }
    const a = read(await createImageBitmap(document.querySelector('canvas'))), b = read(wokenView)
    if (!a.length || a.length !== b.length || a.every(pixel => pixel === a[0])) throw new Error('No views to compare')
    return a.reduce((sum, pixel, n) => sum + (pixel !== b[n]), 0) / a.length
  })()`)
  const parkedMB = delta(blank.readerMB, parked.readerMB)
  return {
    blank, live, parked, ratio, spot, exited, exitMs, wakeMs, firstSteps, wakeSteps, changed, parkedMB,
    liveMB: delta(blank.readerMB, live.readerMB), parkedAllMB: delta(blank.allMB, parked.allMB),
    go: passes(parkedMB, wakeMs, changed, exited),
  }
}
