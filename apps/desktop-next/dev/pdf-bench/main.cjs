// Serve one isolated renderer per job. Reusing a renderer can hang after large files.
const { app, BrowserWindow, contentTracing, protocol } = require('electron')
const http = require('node:http')
const fs = require('node:fs')
const path = require('node:path')
const crypto = require('node:crypto')
const os = require('node:os')
const { execFileSync, spawn } = require('node:child_process')

app.commandLine.appendSwitch('js-flags', ('--expose-gc ' + (process.env.PDF_BENCH_JS_FLAGS ?? '')).trim())
for (const one of (process.env.PDF_BENCH_SWITCHES ?? '').split(' ').filter(Boolean)) app.commandLine.appendSwitch(...one.split('='))
// A hidden, unfocused window's renderer is otherwise put on background priority (efficiency cores): measured 4.5x
// slower JS (a plain loop: 437 ms against Node's 96 ms). The reader's window is the focused one when a person reads.
app.commandLine.appendSwitch('disable-renderer-backgrounding')
app.commandLine.appendSwitch('disable-background-timer-throttling')
app.commandLine.appendSwitch('disable-backgrounding-occluded-windows')
// The page is local and runs only the bench. Its renderer otherwise warns about the missing policy on every job.
process.env.ELECTRON_DISABLE_SECURITY_WARNINGS = 'true'
const assets = path.resolve(__dirname, '../../node_modules/pdfjs-dist')
const [jobsFile, outFile] = process.argv.slice(-2)
const jobs = JSON.parse(fs.readFileSync(jobsFile, 'utf8'))
const processes = jobs.some(job => job.kind === 'reader' && job.process)
if (processes) protocol.registerSchemesAsPrivileged([{ scheme: 'app', privileges: { standard: true, secure: true, supportFetchAPI: true, corsEnabled: true } }])
const parking = processes || jobs.some(job => job.kind === 'park')
if (parking || process.env.VISIBLE !== '1') app.dock?.hide()
if (parking) app.commandLine.appendSwitch('site-per-process')
const DEFAULT_TIMEOUT_MS = 300_000
const BETWEEN_JOBS_MS = 1500
const OVERRIDE_WAIT_MS = 1000
const W = 728
const H = 900
const ENGINE_PAGE = 512 * 1024
const MAX_CAPTURE_HEIGHT = 8192
const TYPES = { '.mjs': 'text/javascript', '.js': 'text/javascript', '.css': 'text/css', '.wasm': 'application/wasm', '.svg': 'image/svg+xml' }
let win
let d
const sessions = new Map()
let at = 0
const cache = new Map()

function send(res, file) {
  fs.readFile(file, (error, data) => {
    if (error) return res.writeHead(404).end()
    res.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' })
    res.end(data)
  })
}
const mb = (kb) => Math.round(kb / 102.4) / 10
const READERS = ['book', 'reader', 'blank']
const BLANK_REST_MS = 5000
const UNITS = { B: 1 / 1024 ** 2, KB: 1 / 1024, MB: 1, GB: 1024 }

function footprintOf(pid) {
  const text = execFileSync('/usr/bin/footprint', ['-p', String(pid)], { encoding: 'utf8', timeout: 60_000 })
  const of = (match) => (match ? Number(match[1]) * UNITS[match[2]] : 0)
  return { total: of(/Footprint:\s*([\d.]+)\s*(B|KB|MB|GB)/.exec(text)), surfaces: of(/^\s*([\d.]+)\s*(B|KB|MB|GB)\s.*\sIOSurface$/m.exec(text)) }
}
// Every page process counts: a reader in a process of its own is still the reader.
function memory() {
  const out = { renderers: 0, gpu: 0, surfaces: 0, total: 0, pages: 0 }
  for (const { pid, type } of app.getAppMetrics()) {
    if (type !== 'Tab' && type !== 'GPU') continue
    const { total, surfaces } = footprintOf(pid)
    out[type === 'GPU' ? 'gpu' : 'renderers'] += total
    if (type === 'GPU') out.surfaces += surfaces
    else out.pages++
    out.total += total
  }
  return out
}

// The memory all the time, not only when it is asked for: what a fling needs at its worst is over when it ends.
const LOOK_MS = 25
const LINE_MS = 250
/** Every window has these, with or without a reader. All else that the app starts counts, a helper of the reader too. */
const SERVICES = /^(network|storage|audio|data_decoder|video_capture|tracing)\./
const looks = []
const phases = []
const phase = (name) => phases.push({ name, at: Date.now() })
function watchMemory() {
  if (!process.env.PDF_BENCH_FOOTPRINTS) return
  const child = spawn(process.env.PDF_BENCH_FOOTPRINTS, [String(process.pid), String(LOOK_MS)], { stdio: ['ignore', 'pipe', 'inherit'] })
  let rest = ''
  child.stdout.setEncoding('utf8').on('data', (text) => {
    const lines = (rest + text).split('\n')
    rest = lines.pop()
    for (const line of lines) {
      const { at, of } = JSON.parse(line)
      const look = { at, renderers: 0, gpu: 0, other: 0, services: 0 }
      for (const [, type, now] of of) {
        if (type === 'footprint' || type === 'vmmap') continue
        look[type === 'renderer' ? 'renderers' : type === 'gpu-process' ? 'gpu' : SERVICES.test(type) ? 'services' : 'other'] += now
      }
      look.total = look.renderers + look.gpu + look.other
      looks.push(look)
    }
  })
  app.on('will-quit', () => child.kill())
}
/** The largest moment of each phase, and the whole of it as a line. */
function watched() {
  if (!looks.length) return {}
  const round = (look) => Object.fromEntries(Object.entries(look).filter(([key]) => key !== 'at').map(([key, value]) => [key, Math.round(value * 10) / 10]))
  const peaks = {}
  phases.forEach(({ name, at }, n) => {
    const within = looks.filter((look) => look.at >= at && look.at < (phases[n + 1]?.at ?? Infinity))
    if (within.length) peaks[name] = round(within.reduce((a, b) => (b.total > a.total ? b : a)))
  })
  const line = []
  for (const look of looks) if (!line.length || look.at - line.at(-1).at >= LINE_MS) line.push(look)
  const start = phases[0]?.at ?? looks[0].at
  const out = { peaks, line: line.map((look) => [Math.round(look.at - start), Math.round(look.renderers), Math.round(look.gpu), Math.round(look.other)]), phases: phases.map(({ name, at }) => [name, at - start]) }
  looks.length = phases.length = 0
  return out
}

// What the memory is made of, by the tools of the computer. Slow, and it stops the process: never in a run that is timed.
function explain(name) {
  for (const { pid, type } of app.getAppMetrics()) {
    if (type !== 'Tab' && type !== 'GPU') continue
    for (const [tool, args] of [['footprint', ['-p']], ['vmmap', ['-summary']]]) {
      let text
      try {
        text = execFileSync('/usr/bin/' + tool, [...args, String(pid)], { encoding: 'utf8', timeout: 120_000, maxBuffer: 1 << 28 })
      } catch (error) {
        text = String(error)
      }
      fs.writeFileSync(`${outFile}.${name}.${type}-${pid}.${tool}.txt`, text)
    }
  }
}

// One answer of the engine for `readSessionFile`.
const files = new Map()
function range(file, offset, length) {
  let known = files.get(file)
  if (!known) {
    const bytes = fs.readFileSync(file)
    files.set(file, (known = { bytes, sha256: crypto.createHash('sha256').update(bytes).digest('hex') }))
  }
  const { bytes, sha256 } = known
  const end = Math.min(offset + Math.min(length || ENGINE_PAGE, ENGINE_PAGE), bytes.length)
  return JSON.stringify({ content: bytes.subarray(offset, end).toString('base64'), encoding: 'base64', size: bytes.length, sha256, nextOffset: end < bytes.length ? end : null, mediaType: 'application/pdf' })
}

// Keep the snapshot beside the job list in the run's private temporary directory.
async function snapshot(client, index) {
  const file = path.join(path.dirname(jobsFile), `viewer-${index}.heapsnapshot`)
  const fd = fs.openSync(file, 'wx', 0o600)
  let failure
  function chunk(_event, method, params, session) {
    if (session || method !== 'HeapProfiler.addHeapSnapshotChunk' || failure) return
    try {
      fs.writeFileSync(fd, params.chunk)
    } catch (error) {
      failure = error
    }
  }
  client.on('message', chunk)
  try {
    await client.sendCommand('HeapProfiler.takeHeapSnapshot')
    if (failure) throw failure
    return file
  } finally {
    client.off('message', chunk)
    fs.closeSync(fd)
  }
}

async function metrics(gc) {
  if (gc) {
    for (let n = 0; n < 2; n++) {
      await d.sendCommand('HeapProfiler.collectGarbage').catch(() => {})
      for (const sid of sessions.keys()) await d.sendCommand('HeapProfiler.collectGarbage', {}, sid).catch(() => {})
    }
  }
  const rpid = win.webContents.getOSProcessId()
  const out = { renderer: 0, gpu: 0, browser: 0, utility: 0, other: 0 }
  for (const p of app.getAppMetrics()) {
    const kb = p.memory.workingSetSize
    if (p.pid === rpid) out.renderer += kb
    else if (p.type === 'GPU') out.gpu += kb
    else if (p.type === 'Browser') out.browser += kb
    else if (p.type === 'Utility') out.utility += kb
    else out.other += kb
  }
  for (const key of Object.keys(out)) out[key] = mb(out[key])
  const main = await d.sendCommand('Runtime.getHeapUsage').catch(() => ({ usedSize: 0 }))
  const workers = []
  for (const [sid, info] of sessions) {
    const heap = await d.sendCommand('Runtime.getHeapUsage', {}, sid).catch(() => undefined)
    if (heap) workers.push({ url: info.url.split('/').pop(), used: Math.round(heap.usedSize / 1e5) / 10 })
  }
  return { ...out, mainHeap: Math.round(main.usedSize / 1e5) / 10, workers }
}

function frames(file) {
  const bytes = fs.readFileSync(file)
  const t0 = performance.now()
  const sha = crypto.createHash('sha256').update(bytes).digest('hex')
  const t1 = performance.now()
  const PAGE = 512 * 1024
  const list = []
  for (let offset = 0, n = 0; offset < bytes.length; offset += PAGE, n++) {
    const end = Math.min(offset + PAGE, bytes.length)
    list.push(JSON.stringify({ id: `r${n}`, result: { content: bytes.subarray(offset, end).toString('base64'), encoding: 'base64', size: bytes.length, sha256: sha, nextOffset: end < bytes.length ? end : null, mediaType: 'application/pdf' } }))
  }
  const t2 = performance.now()
  return { shaMs: t1 - t0, buildMs: t2 - t1, frames: list }
}

// Attach only while measuring frame work. A debugger left on the frame prevents process exit.
async function measureFling(frame, client) {
  const attach = autoAttach => client.sendCommand('Target.setAutoAttach', { autoAttach, waitForDebuggerOnStart: false, flatten: true })
  await attach(true)
  try {
    const id = [...sessions].find(([, info]) => info.type === 'iframe' && info.url === frame.url)?.[0]
    if (!id) throw new Error('No reader frame metrics')
    const work = async () => {
      const { metrics } = await client.sendCommand('Performance.getMetrics', {}, id)
      return Object.fromEntries(metrics.map(({ name, value }) => [name, value]))
    }
    await client.sendCommand('Performance.enable', {}, id)
    const from = await work()
    const result = await frame.executeJavaScript('fling()')
    const to = await work()
    return { ...result, flingTaskMs: (to.TaskDuration - from.TaskDuration) * 1000, flingScriptMs: (to.ScriptDuration - from.ScriptDuration) * 1000 }
  } finally {
    await attach(false)
  }
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url, 'http://127.0.0.1')
  if (!prefix || !url.pathname.startsWith(prefix)) return res.writeHead(404).end()
  url.pathname = url.pathname.slice(prefix.length - 1)
  const p = url.searchParams.get('p')
  if (url.pathname === '/shell' && jobs[at - 1].kind === 'park') {
    res.writeHead(200, { 'content-type': 'text/html' })
    return res.end(`<!doctype html><style>body{margin:0;background:#888}canvas,iframe{position:absolute;inset:0;border:0;width:${W}px;height:${H}px}</style><canvas></canvas>`)
  }
  if (url.pathname === '/') {
    res.writeHead(200, { 'content-type': 'text/html' })
    // An empty pane, drawn for some frames: what a window costs before there is a reader in it.
    if (jobs[at - 1].kind === 'blank') return res.end(`<!doctype html><style>html{background:#888}#pane{position:absolute;inset:0 auto auto 0;width:${W}px;height:${H}px;background:#fff}</style><div id=pane></div><script>let n=0;(function draw(){document.getElementById('pane').style.background=n%2?'#fff':'#fefefe';if(++n<60)requestAnimationFrame(draw)})()</script>`)
    return res.end(`<!doctype html><meta charset=utf-8><link rel=stylesheet href="${[...READERS, 'park'].includes(jobs[at - 1].kind) ? 'bench.css' : 'pdfjs/web/pdf_viewer.css'}"><style>html,body{margin:0;background:#888}#pane{position:absolute;left:0;top:0;width:${W}px;height:${H}px;overflow:auto}</style><div id=pane><div class=pdfViewer></div></div><script type=module src="bench.js"></script>`)
  }
  if (url.pathname === '/bench.js') return send(res, process.env.PDF_BENCH_JS)
  if (url.pathname === '/pdf.worker.js') return send(res, path.join(path.dirname(process.env.PDF_BENCH_JS), 'pdf.worker.js'))
  if (url.pathname === '/bench.css') return send(res, path.join(path.dirname(process.env.PDF_BENCH_JS), 'bench.css'))
  if (url.pathname === '/paintWorker.ts') return send(res, path.join(path.dirname(process.env.PDF_BENCH_JS), 'paintWorker.js'))
  if (url.pathname === '/index.worker.ts') return send(res, path.join(path.dirname(process.env.PDF_BENCH_JS), 'index.worker.js'))
  if (url.pathname === '/key.worker.ts') return send(res, path.join(path.dirname(process.env.PDF_BENCH_JS), 'key.worker.js'))
  if (url.pathname === '/cache') {
    const key = url.searchParams.get('k')
    if (jobs[at - 1].pass === 'warm' && req.method === 'GET') {
      if (key === null) return res.end(JSON.stringify([...cache.keys()]))
      if (!cache.has(key)) return res.writeHead(404).end()
      return res.end(cache.get(key))
    }
    if (jobs[at - 1].pass !== 'cold' || req.method !== 'POST' || !key) return res.writeHead(400).end()
    const current = prefix
    const chunks = []
    req.on('data', (chunk) => chunks.push(chunk))
    req.on('end', () => {
      if (current !== prefix) return res.writeHead(409).end()
      cache.set(key, Buffer.concat(chunks))
      res.end()
    })
    return
  }
  if (url.pathname.startsWith('/pdfjs/')) {
    let file
    try {
      file = path.resolve(assets, decodeURIComponent(url.pathname.slice(7)))
    } catch {
      return res.writeHead(400).end()
    }
    if (!file.startsWith(assets + path.sep) || file.includes('\0')) return res.writeHead(404).end()
    return send(res, file)
  }
  if (url.pathname === '/file' || url.pathname === '/frames') {
    if (!p || p !== jobs[at - 1].path) return res.writeHead(404).end()
  }
  if (url.pathname === '/file') return send(res, p)
  if (url.pathname === '/frames') {
    let built
    try {
      built = frames(p)
    } catch {
      return res.writeHead(500).end()
    }
    res.writeHead(200, { 'content-type': 'application/json' })
    return res.end(JSON.stringify(built))
  }
  if (url.pathname === '/range') {
    if (!p || p !== jobs[at - 1].path) return res.writeHead(404).end()
    const answer = range(p, Number(url.searchParams.get('offset')), Number(url.searchParams.get('length')))
    setTimeout(() => res.writeHead(200, { 'content-type': 'application/json' }).end(answer), jobs[at - 1].engineMs ?? 0)
    return
  }
  if (jobs[at - 1].process && url.pathname === '/pane.png') {
    win.webContents.capturePage({ x: 0, y: 0, width: W, height: H }, { stayHidden: true }).then(
      image => res.writeHead(200, { 'content-type': 'image/png', 'cache-control': 'no-store' }).end(image.toPNG()),
      () => res.writeHead(500).end(),
    )
    return
  }
  if (jobs[at - 1].process && url.pathname === '/reader') {
    const frame = win.webContents.mainFrame.frames[0]
    const action = url.searchParams.get('action')
    if (!frame || frame.osProcessId === win.webContents.getOSProcessId() || !['pages', 'index', 'fling', 'scrollTopOfBook', 'wheel', 'key'].includes(action)) return res.writeHead(409).end()
    const result = action === 'fling' ? measureFling(frame, d) : frame.executeJavaScript(action + '()')
    result.then(value => res.end(JSON.stringify(value ?? null)), () => res.writeHead(500).end())
    return
  }
  if (url.pathname === '/phase') {
    phase(url.searchParams.get('name'))
    return res.end('null')
  }
  if (url.pathname === '/explain') {
    if (jobs[at - 1].explain) explain(url.searchParams.get('name'))
    return res.end('null')
  }
  if (url.pathname === '/memory') {
    try {
      return res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(memory()))
    } catch (error) {
      return res.writeHead(500).end(String(error))
    }
  }
  if (url.pathname === '/work') {
    d.sendCommand('Performance.enable').then(() => d.sendCommand('Performance.getMetrics')).then(
      ({ metrics: all }) => res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(Object.fromEntries(all.map((one) => [one.name, one.value])))),
      (error) => res.writeHead(500).end(String(error)),
    )
    return
  }
  if (url.pathname === '/snapshot' && jobs[at - 1].snapshot) {
    snapshot(d, at).then((file) => res.writeHead(200).end(file), (e) => res.writeHead(500).end(String(e)))
    return
  }
  // Capture the actual Chromium raster, including embedded fonts outside the visible pane.
  if (url.pathname === '/page.png' && jobs[at - 1].kind === 'vector') {
    const height = Number(url.searchParams.get('height'))
    if (!Number.isInteger(height) || height < 1 || height > MAX_CAPTURE_HEIGHT) return res.writeHead(400).end()
    d.sendCommand('Page.captureScreenshot', {
      format: 'png', captureBeyondViewport: true, clip: { x: 0, y: 0, width: W, height, scale: 1 },
    }).then(({ data }) => res.writeHead(200, { 'content-type': 'image/png', 'cache-control': 'no-store' }).end(Buffer.from(data, 'base64')),
      (error) => res.writeHead(500).end(String(error)))
    return
  }
  if (url.pathname === '/metrics') {
    metrics(url.searchParams.get('gc') === '1').then((m) => res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(m)), (e) => res.writeHead(500).end(String(e)))
    return
  }
  if (url.pathname === '/pressure') {
    d.sendCommand('Memory.simulatePressureNotification', { level: 'critical' }).then(
      () => setTimeout(() => res.writeHead(200).end('ok'), 3000),
      (e) => res.writeHead(500).end(String(e)),
    )
    return
  }
  if (url.pathname === '/footprint') {
    const pids = { renderer: win.webContents.getOSProcessId(), gpu: app.getAppMetrics().find((p) => p.type === 'GPU')?.pid }
    const out = {}
    for (const [name, pid] of Object.entries(pids)) {
      try {
        out[name] = require('node:child_process').execFileSync('/usr/bin/footprint', ['-p', String(pid)], { encoding: 'utf8', timeout: 60_000 }).split('\n').slice(0, 30).join('\n')
      } catch {
        // The bench reads only whether footprint answered, not why it did not.
        out[name] = 'footprint did not answer for this process'
      }
    }
    res.writeHead(200, { 'content-type': 'application/json' })
    return res.end(JSON.stringify(out))
  }
  if (url.pathname === '/report' && req.method === 'POST') {
    const current = prefix
    let body = ''
    req.setEncoding('utf8')
    req.on('data', (chunk) => (body += chunk))
    req.on('end', () => {
      if (current !== prefix) return res.writeHead(409).end()
      try {
        report = JSON.parse(body)
        res.writeHead(200).end('ok')
      } catch {
        res.writeHead(400).end()
      }
    })
    return
  }
  if (url.pathname === '/next' && report) {
    res.writeHead(200).end('ok')
    finish(prefix, report)
    return
  }
  res.writeHead(404).end()
})

let watchdog
let prefix
let report
function finish(current, row) {
  if (!prefix || prefix !== current) return
  prefix = undefined
  clearTimeout(watchdog)
  const job = jobs[at - 1]
  fs.appendFileSync(outFile, JSON.stringify({ ...row, ...watched(), job, load: os.loadavg()[0] }) + '\n')
  const result = row.result ?? {}
  const values = {
    ...result,
    ...result.marks,
    fitP50: (result.fit ?? result.fitSample)?.p50,
    computeP50: result.printIntent_noFrameWait?.p50,
    canvasMaxMB: (result.canvasHeldWhileScrolling_MB ?? result.canvasMB)?.max,
    rendererMB: result.metrics?.renderer,
  }
  const summary = Object.entries(values)
    .filter(([key, value]) => typeof value === 'number' || key === 'failed' && typeof value === 'string')
    .map(([key, value]) => key + '=' + value).join(' ')
  console.log(job.kind, job.pass ?? job.label ?? job.theme ?? '', row.error ?? summary)
  if (win && !win.isDestroyed()) win.destroy()
  win = undefined
  setTimeout(next, BETWEEN_JOBS_MS)
}

async function next() {
  if (at >= jobs.length) {
    server.close()
    if (jobs.some((job) => job.explain)) await contentTracing.stopRecording(outFile + '.trace.json')
    app.quit()
    return
  }
  const job = jobs[at++]
  if (job.pass !== 'warm') cache.clear()
  report = undefined
  sessions.clear()
  // A fresh URL also keeps late requests from a previous renderer out of this job.
  const current = '/' + crypto.randomUUID() + '/'
  prefix = current
  watchdog = setTimeout(() => finish(current, { error: 'timeout' }), job.timeout ?? DEFAULT_TIMEOUT_MS)
  try {
    phase('window')
    await makeWindow(current)
    if (current !== prefix) return
    if (job.kind === 'park') {
      const { runPark } = require(path.join(path.dirname(process.env.PDF_BENCH_JS), 'park.cjs'))
      const base = `http://127.0.0.1:${server.address().port}${current}`
      const result = await runPark(win, base, job)
      finish(current, { result })
      return
    }
    if (READERS.includes(job.kind)) {
      // The override answers only once the page's widget takes the new size, and a hidden widget may never take it, or
      // not before a page loads. The browser keeps the override and applies it to the page; the job reports the ratio.
      await win.loadURL('about:blank')
      if (current !== prefix) return
      const applied = d.sendCommand('Emulation.setDeviceMetricsOverride', { width: W, height: H, deviceScaleFactor: 2, mobile: false }).catch(() => {})
      await Promise.race([applied, new Promise((done) => setTimeout(done, OVERRIDE_WAIT_MS))])
    }
    if (current !== prefix) return
    await win.loadURL(`http://127.0.0.1:${server.address().port}${current}?job=${encodeURIComponent(JSON.stringify(job))}`)
    if (job.kind === 'blank') setTimeout(() => finish(current, { result: memory() }), BLANK_REST_MS)
  } catch (error) {
    finish(current, { error: String(error) })
  }
}

app.on('window-all-closed', () => {})
app.whenReady().then(async () => {
  if (processes) {
    const root = path.join(path.dirname(process.env.PDF_BENCH_JS), 'frame')
    protocol.handle('app', async request => {
      const { host, pathname } = new URL(request.url)
      const file = path.resolve(root, '.' + decodeURIComponent(pathname))
      if (host !== 'pdf' || !file.startsWith(root + path.sep)) return new Response(null, { status: 404 })
      const bytes = await fs.promises.readFile(file).catch(() => null)
      return new Response(bytes, { status: bytes ? 200 : 404, headers: { 'Content-Type': path.extname(file) === '.html' ? 'text/html' : TYPES[path.extname(file)] ?? 'application/octet-stream' } })
    })
  }
  watchMemory()
  if (jobs.some((job) => job.explain)) {
    await contentTracing.startRecording({
      included_categories: ['disabled-by-default-memory-infra'], excluded_categories: ['*'],
      memory_dump_config: { allowed_dump_modes: ['background', 'light', 'detailed'], triggers: [{ mode: 'detailed', min_time_between_dumps_ms: 3000, type: 'periodic_interval' }] },
    })
  }
  await new Promise((done) => server.listen(0, '127.0.0.1', done))
  next()
})

async function makeWindow(current) {
  win = new BrowserWindow({ width: W + 40, height: H + 40, x: 40, y: 40, show: !parking && !READERS.includes(jobs[at - 1].kind) && process.env.VISIBLE === '1', focusable: false, paintWhenInitiallyHidden: true, webPreferences: { backgroundThrottling: false, sandbox: true, contextIsolation: true } })
  win.webContents.on('console-message', (event) => {
    const message = event.message ?? event
    if (typeof message === 'string' && /error|Error|warn/i.test(message)) console.log('PAGE', message.slice(0, 300))
  })
  win.webContents.on('render-process-gone', (_e, details) => {
    finish(current, { crashed: true, error: 'render-process-gone', details })
  })
  d = win.webContents.debugger
  d.attach('1.3')
  d.on('message', (_e, method, params) => {
    if (current !== prefix) return
    if (method === 'Target.attachedToTarget') sessions.set(params.sessionId, params.targetInfo)
    if (method === 'Target.detachedFromTarget') sessions.delete(params.sessionId)
  })
  // Attached to a frame, the debugger keeps its process: a parked reader would never seem to end.
  if (parking) return
  await d.sendCommand('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true })
  win.webContents.on('did-finish-load', () => d.sendCommand('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true }).catch(() => {}))
}
