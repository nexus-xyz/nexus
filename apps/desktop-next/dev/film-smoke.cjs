// Run with Electron from this checkout. Plain Node with --build-only checks the fixture without a display.
const assert = require('node:assert/strict')
const fs = require('node:fs')
const { tmpdir } = require('node:os')
const { join, resolve } = require('node:path')
const { setTimeout: delay } = require('node:timers/promises')
const { Worker, isMainThread, workerData } = require('node:worker_threads')
const SRGB = '--force-color-profile=srgb'
const LIMIT = 30_000
const home = isMainThread ? fs.realpathSync(fs.mkdtempSync(join(tmpdir(), 'film smoke '))) : ''

function build() {
  const { buildSync } = require('esbuild')
  const root = resolve(__dirname, '..')
  const options = {
    absWorkingDir: root, bundle: true, external: ['electron'], format: 'cjs',
    alias: { '@shared': join(root, 'src/shared') },
  }
  buildSync({
    ...options, platform: 'node', outfile: join(home, 'main/stage.cjs'),
    stdin: { resolveDir: root, contents: "export * from './src/main/film/stage'; export * from './src/main/film/project'" },
  })
  buildSync({ ...options, platform: 'browser', entryPoints: ['src/preload/film.ts'], outfile: join(home, 'preload/film.cjs') })
  fs.writeFileSync(join(home, 'main/film.js'), '(' + worker.toString() + ')()')
  fs.writeFileSync(join(home, 'preload/film-page.cjs'), '(' + film.toString() + ')()')
  fs.writeFileSync(join(home, 'preload/shell.cjs'), "require('electron').ipcRenderer.on('film-port', (event, session) => window.postMessage(session, '*', event.ports))")
  for (const file of ['main/stage.cjs', 'main/film.js', 'preload/film.cjs', 'preload/film-page.cjs', 'preload/shell.cjs']) {
    new (require('node:vm').Script)(fs.readFileSync(join(home, file), 'utf8'))
  }
}

// A real utility process, with no project imports.
function worker() {
  const fs = require('node:fs')
  const { join } = require('node:path')
  let cache
  process.parentPort.on('message', ({ data }) => {
    if (data.kind === 'close') return process.exit()
    if (data.kind === 'open') cache = data.cache
    const revision = data.kind === 'reload' ? 'bbbb2222' : 'aaaa1111'
    const part = revision.repeat(2) + '.js'
    fs.writeFileSync(join(cache, part), 'export default ' + (revision === 'aaaa1111' ? 50 : 200))
    process.parentPort.postMessage({
      kind: 'built',
      built: {
        revision, assets: 'public', inputs: [], sounds: null, scenes: null, film: part, vendor: '0123456789abcdef.js', css: null,
        composition: { id: 'Demo', width: 320, height: 180, fps: 30, duration: 240 },
      },
    })
  })
}

// Both the native view and the offscreen window run this script through the production scheme and preload.
function film() {
  const page = globalThis
  let transport
  let revision
  let edit
  let committed
  const draw = (frames, columns, width) => {
    committed = frames[0]
    const height = Math.round(width * 9 / 16)
    const root = page.document.querySelector('main')
    root.replaceChildren()
    frames.forEach((frame, i) => {
      const tile = page.document.createElement('div')
      Object.assign(tile.style, {
        position: 'absolute', left: (i % columns) * width + 'px', top: Math.floor(i / columns) * height + 'px',
        width: width + 'px', height: height + 'px', background: 'rgb(' + frame + ',80,' + edit + ')',
      })
      tile.textContent = String(frame)
      root.append(tile)
    })
    return { width: columns * width, height: Math.ceil(frames.length / columns) * height }
  }
  const tick = () => new Promise((done) => page.requestAnimationFrame(done))
  page.addEventListener('message', ({ source, data, ports }) => {
    if (source !== page || data?.kind !== 'nexus:film-port') return
    const port = ports[0]
    if (data.to === 'window') {
      transport = port
      port.onmessage = async ({ data }) => {
        if (data.kind !== 'seek') return
        draw([data.frame], 1, page.innerWidth)
        await tick()
        await tick()
        transport.postMessage({ kind: 'clock', frame: data.frame, revision, sent: Date.now(), playing: false, waiting: false, rate: 1, seq: data.seq })
      }
      return
    }
    port.onmessage = async ({ data }) => {
      if (data.kind === 'hold') return port.postMessage({ kind: 'held', id: data.id, revision, frame: committed, playing: false })
      revision = data.parts.revision
      edit = (await import(data.parts.film)).default
      // Hold the first draw on the replacement until the shell has inspected the cover.
      if (data.kind === 'show' && parseInt(revision, 16) === 61) {
        while (!page.release) await tick()
      }
      const frames = data.frames ?? [data.frame]
      const size = draw(frames, data.columns ?? 1, data.width ?? page.innerWidth)
      await tick()
      await tick()
      port.postMessage({ kind: 'drawn', id: data.id, revision, frames, ...size })
    }
    port.postMessage({ kind: 'ready' })
  })
}

async function until(read) {
  for (let count = 0; count < 500; count++) {
    const value = read()
    if (value) return value
    await delay(10)
  }
  throw Error('Timed out waiting for the stage')
}

function pixel(image, x, y, frame, edit) {
  assert(!image.isEmpty())
  const { width, height } = image.getSize()
  const bytes = image.toBitmap({ scaleFactor: 1 })
  assert.equal(bytes.length, width * height * 4)
  assert(x < width && y < height)
  const i = (y * width + x) * 4
  const rgb = [bytes[i + 2], bytes[i + 1], bytes[i]]
  assert(rgb.every((value, j) => Math.abs(value - [frame, 80, edit][j]) <= 5), JSON.stringify({ rgb, frame, edit }))
}

function listen() {
  const page = globalThis
  page.received = 0
  page.addEventListener('message', (event) => {
    if (event.data !== 'demo') return
    page.received++
    page.port = event.ports[0]
    page.ended = new Promise((done) => page.port.addEventListener('close', () => done(true)))
    page.port.start()
  })
}

async function smoke({ app, BrowserWindow, ImageView, nativeImage, webContents }) {
  const { Stage, filesFor, joinProject } = require(join(home, 'main/stage.cjs'))
  const folder = join(home, 'project')
  fs.mkdirSync(join(folder, 'public'), { recursive: true })
  fs.writeFileSync(join(folder, 'public/clip.wav'), '0123456789')
  const files = await filesFor(folder, null)
  // As the app's own window (src/main/windows.ts): a film must draw an edit while other windows cover it.
  const shell = new BrowserWindow({
    show: true, width: 480, height: 360, useContentSize: true,
    webPreferences: { preload: join(home, 'preload/shell.cjs'), sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
  })
  await shell.loadURL('data:text/html,<main></main>')
  const run = (script) => shell.webContents.executeJavaScript(script)
  await run('(' + listen.toString() + ')()')
  const connect = async (count) => {
    assert.equal(await run('received'), count - 1)
    await run("window.nextPort = new Promise(done => addEventListener('message', () => done(true), { once: true })); true")
    assert(await stage.connect(shell))
    assert(await run('nextPort'))
    assert.equal(await run('received'), count)
  }
  let shown
  let problem
  const stage = new Stage('demo', {
    visible() {}, say(message) { problem = message }, failed(error) { problem = error }, drawn(built) { shown = built },
  })
  const place = { session: 'demo', rect: { x: 24, y: 40, width: 320, height: 180 } }
  stage.place(shell, place)
  const owner = (message) => {
    if (message.kind === 'built') stage.show(files, message.built)
    if (message.kind === 'problem') problem = message
  }
  const project = joinProject(files, owner)
  const wait = (revision) => until(() => {
    assert(!problem, JSON.stringify(problem))
    return shown?.revision === revision && shown
  })
  const first = await wait('aaaa1111')
  const view = shell.contentView.children.find((v) => v.webContents?.getURL().startsWith('film:'))
  assert.deepEqual(view.getBounds(), place.rect)
  const wc = view.webContents
  const url = wc.getURL()
  await connect(1)
  const clock = await run("new Promise(done => { port.onmessage = e => done(e.data); port.postMessage({ kind: 'seek', frame: 93, seq: 1 }) })")
  assert.equal(clock.frame, 93)
  assert.equal(clock.revision, first.revision)
  pixel(nativeImage.createFromDataURL(await stage.still()), 40, 50, 93, 50)
  stage.place(shell, { ...place, rect: null })
  assert(!shell.contentView.children.includes(view))
  stage.place(shell, place)
  assert(shell.contentView.children.includes(view))
  const bounds = shell.getBounds()
  const cover = process.env.SMOKE_NO_COVER ? null : new BrowserWindow({
    x: bounds.x - 4, y: bounds.y - 4, width: bounds.width + 8, height: bounds.height + 8, frame: false, focusable: false, alwaysOnTop: true, hasShadow: false,
  })
  await cover?.loadURL('data:text/html,covers the film')
  await delay(1500)
  project.worker.reload()
  const second = await wait('bbbb2222')
  pixel(nativeImage.createFromDataURL(await stage.still()), 40, 50, 93, 200)
  for (const b of [first, second]) {
    const frames = [0, 45, 93, 110, 202, 239]
    const image = nativeImage.createFromBuffer(await project.looker.take(owner, b, frames, 160, 'sheet'))
    frames.forEach((frame, i) => pixel(image, i % 3 * 160 + 40, Math.floor(i / 3) * 90 + 50, frame, b === first ? 50 : 200))
  }
  if (cover) {
    const page = cover.webContents
    cover.destroy()
    await until(() => page.isDestroyed())
  }
  const look = BrowserWindow.getAllWindows().find((win) => win !== shell)
  assert(look && !look.isVisible() && look.webContents.isAudioMuted())
  const before = webContents.getAllWebContents().length
  const check = await wc.executeJavaScript('(' + inspect.toString() + ')()')
  assert.deepEqual(check, ['undefined', 'undefined', 'undefined', true, true, 206, '234', 416])
  await wc.executeJavaScript("location.href = 'app://blocked/'; true")
  await delay(100)
  assert.equal(wc.getURL(), url)
  assert.equal(webContents.getAllWebContents().length, before)
  const session = wc.session
  const child = app.getAppMetrics().find((item) => item.name === 'Video')
  assert(child)

  // The first two edits already ran on both pages.
  for (let n = 3; n <= 61; n++) {
    const revision = n.toString(16).padStart(8, '0')
    const film = revision.repeat(2) + '.js'
    const color = n % 2 ? 128 + n : n
    fs.writeFileSync(join(files.cache, film), 'export default ' + color)
    const built = { ...second, revision, film }
    stage.show(files, built)
    const picture = project.looker.take(owner, built, [93], 320, 'look')
    if (n === 61) {
      assert(await run('ended'))
      await connect(2)
      const views = shell.contentView.children
      assert(views.at(-1) instanceof ImageView)
      assert(!views.includes(view))
      pixel(nativeImage.createFromDataURL(await stage.still()), 40, 50, 93, 60)
      const next = views.find((v) => v.webContents?.getURL().startsWith('film:'))
      await next.webContents.executeJavaScript('globalThis.release = true')
    }
    await wait(revision)
    pixel(nativeImage.createFromBuffer(await picture), 40, 50, 93, color)
    if (n <= 60) {
      assert(shell.contentView.children.includes(view))
      assert(!look.isDestroyed())
    }
  }
  await until(() => wc.isDestroyed() && look.isDestroyed())
  assert(!shell.contentView.children.some((v) => v instanceof ImageView))
  pixel(nativeImage.createFromDataURL(await stage.still()), 40, 50, 93, 189)
  stage.sleep()
  assert(await run('ended'))
  shown = null
  stage.show(files, second)
  await wait(second.revision)
  await connect(3)
  const replacement = shell.contentView.children.find((v) => v.webContents?.getURL().startsWith('film:'))
  shown = null
  replacement.webContents.forcefullyCrashRenderer()
  assert(await run('ended'))
  await connect(4)
  await wait(second.revision)
  pixel(nativeImage.createFromDataURL(await stage.still()), 40, 50, 93, 200)
  project.leave()
  stage.close()
  assert(!shell.contentView.children.includes(view))
  await until(() => wc.isDestroyed() && look.isDestroyed() && !app.getAppMetrics().some(({ pid }) => pid === child.pid))
  assert(!session.protocol.isProtocolHandled('film'))
  shell.destroy()
  await until(() => !webContents.getAllWebContents().length && !BrowserWindow.getAllWindows().length)
}

async function inspect() {
  const page = globalThis
  const range = (bytes) => page.fetch('/clip.wav', { headers: { Range: 'bytes=' + bytes } })
  const one = await range('2-4')
  const denied = await page.fetch('app://blocked/').then(() => false, () => true)
  return [typeof page.nexus, typeof page.require, typeof page.process, page.open('/page.js') === null, denied, one.status, await one.text(), (await range('20-')).status]
}

if (!isMainThread) {
  // Even app.exit can stall on the main thread. Only this smoke process shares our pid.
  setTimeout(() => process.kill(process.pid, 'SIGKILL'), Math.max(0, workerData - Date.now()))
} else if (process.argv.includes('--build-only')) {
  try {
    build()
    console.log('PASS fixture build')
  } finally {
    fs.rmSync(home, { recursive: true, force: true })
  }
} else if (!process.argv.includes(SRGB)) {
  // A picture of a page is in the screen's own colours, and the checks compare with sRGB. Electron reads this only as it starts.
  fs.rmSync(home, { recursive: true, force: true })
  console.error(`Start Electron with ${SRGB}`)
  process.exit(2)
} else {
  const electron = require('electron')
  const { app, protocol } = electron
  app.once('quit', () => {
    try {
      fs.rmSync(home, { recursive: true, force: true, maxRetries: 3 })
    } catch {
      console.error('The temporary profile is still in use.')
    }
  })
  app.setPath('userData', home)
  app.setPath('sessionData', home)
  protocol.registerSchemesAsPrivileged([{ scheme: 'film', privileges: { standard: true, secure: true, supportFetchAPI: true, stream: true } }])
  app.on('window-all-closed', () => {})
  new Worker(__filename, { workerData: Date.now() + LIMIT + 1_000 }).unref()
  const timeout = setTimeout(() => finish(Error('Timed out')), LIMIT)
  function finish(error) {
    clearTimeout(timeout)
    if (error) console.error(error)
    else console.log('PASS stage, recycling, ports, pixels, isolation and cleanup')
    app.exit(error ? 1 : 0)
  }
  app.whenReady().then(build).then(() => smoke(electron)).then(() => finish(), finish)
}
