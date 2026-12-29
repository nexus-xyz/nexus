// Drives a sandbox's Electron app through Chromium's remote debugging port, with Playwright.
//
//   node electron_driver.mjs <apps/desktop-next folder> <port> '<request JSON>'
//
// It attaches, does one thing, prints one JSON line and detaches: the app runs on whatever happens here. Called by
// nexus-sandbox (sandbox_electron.py); see .agent/skills/desktop-sandbox/SKILL.md.
//
// Requests: {"cmd": "ready"} | {"cmd": "tree"} | {"cmd": "click", "x", "y"} | {"cmd": "click", "role", "name"} |
// {"cmd": "click", "text"} | {"cmd": "click", "selector"} | {"cmd": "type", "text"} | {"cmd": "keys", "keys"} |
// {"cmd": "shot", "out"} | {"cmd": "eval", "js"} | {"cmd": "app", "method", "params"} |
// {"cmd": "core", "server", "call", "args"} | {"cmd": "calls"} | {"cmd": "open", "address"} | {"cmd": "windows"}

import { randomUUID } from 'node:crypto'
import { createRequire } from 'node:module'
import { existsSync, readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'

const [given, port, text] = process.argv.slice(2)
const appDir = given && resolve(given)

function answer(value) {
  process.stdout.write(JSON.stringify(value) + '\n')
}
function fail(message) {
  answer({ error: message })
  process.exit(1)
}

if (!appDir || !port || !text) fail('usage: electron_driver.mjs <apps/desktop-next> <port> <request JSON>')
let request
try {
  request = JSON.parse(text)
} catch (error) {
  fail(`the request is not JSON: ${error.message}`)
}

function playwright() {
  try {
    return createRequire(join(appDir, 'package.json'))('playwright-core').chromium
  } catch {
    fail(`no playwright-core in ${appDir}/node_modules: run \`npm ci\` there.`)
  }
}

/** `ctrl-a`, `shift-tab`, `cmd-k` as the GPUI driver takes them, or Playwright's own `Control+a`. */
export function keyOf(word) {
  if (word.includes('+')) return word
  const names = { ctrl: 'Control', control: 'Control', alt: 'Alt', shift: 'Shift', cmd: 'Meta', meta: 'Meta', super: 'Meta' }
  const keys = { enter: 'Enter', tab: 'Tab', escape: 'Escape', esc: 'Escape', space: ' ', backspace: 'Backspace', delete: 'Delete', up: 'ArrowUp', down: 'ArrowDown', left: 'ArrowLeft', right: 'ArrowRight', home: 'Home', end: 'End', pageup: 'PageUp', pagedown: 'PageDown' }
  const parts = word.split('-')
  const key = parts.pop()
  const main = keys[key.toLowerCase()] ?? (/^f\d+$/i.test(key) ? key.toUpperCase() : key)
  return [...parts.map((part) => names[part.toLowerCase()] ?? part), main].join('+')
}

/** The app's own window: its page loads from app://nexus/, or from the dev server's address. */
function isAppPage(page) {
  const url = page.url()
  return url.startsWith('app://nexus') || url.startsWith('http://localhost') || url.startsWith('http://127.0.0.1')
}

async function appPage(browser, wait) {
  const end = Date.now() + wait
  for (;;) {
    const pages = browser.contexts().flatMap((context) => context.pages())
    const page = pages.find(isAppPage)
    if (page) return page
    if (Date.now() > end) throw new Error(`no window of the app among ${pages.length} pages: ${pages.map((p) => p.url()).join(', ') || 'none'}`)
    await new Promise((resolve) => setTimeout(resolve, 200))
  }
}

/** The calls of the core protocol, from the copy of packages/kit that the app carries. */
function coreCalls() {
  const file = join(appDir, 'src', 'shared', 'nexus-kit', 'protocol', 'types.ts')
  if (!existsSync(file)) return []
  const found = new Set()
  for (const [, name] of readFileSync(file, 'utf8').matchAll(/^ {2}([a-zA-Z]+): \{ args: /gm)) found.add(name)
  return [...found].sort()
}

async function run(page) {
  switch (request.cmd) {
    case 'ready':
      await page.locator('html[data-ready]').waitFor({ timeout: request.timeout ?? 60_000 })
      return { ready: true, url: page.url(), title: await page.title() }
    case 'windows':
      return { windows: page.context().pages().map((p) => ({ url: p.url() })) }
    case 'tree':
      return { tree: await page.locator(request.selector ?? 'body').ariaSnapshot() }
    case 'click': {
      if (typeof request.x === 'number' && typeof request.y === 'number') {
        await page.mouse.click(request.x, request.y)
        return { clicked: { x: request.x, y: request.y } }
      }
      const target = request.role
        ? page.getByRole(request.role, request.name ? { name: request.name, exact: !!request.exact } : {})
        : request.text
          ? page.getByText(request.text, { exact: !!request.exact })
          : request.selector
            ? page.locator(request.selector)
            : null
      if (!target) throw new Error('click needs X Y, --role [--name], --text or --selector')
      const count = await target.count()
      if (count === 0) throw new Error('nothing on the page matches')
      await target.nth(request.nth ?? 0).click({ timeout: 10_000 })
      return { clicked: request.role ? { role: request.role, name: request.name } : request.text ? { text: request.text } : { selector: request.selector }, matches: count }
    }
    case 'type':
      await page.keyboard.type(request.text)
      return { typed: request.text.length }
    case 'keys': {
      const pressed = request.keys.split(/\s+/).filter(Boolean).map(keyOf)
      for (const key of pressed) await page.keyboard.press(key)
      return { pressed }
    }
    case 'shot':
      await page.screenshot({ path: request.out })
      return { saved: request.out }
    case 'open':
      await page.evaluate((to) => void (location.hash = to), request.address)
      return { opened: request.address }
    case 'eval':
      return { result: await page.evaluate(request.js) }
    case 'app':
      return {
        result: await page.evaluate(
          ([method, params]) => {
            if (!window.nexus) throw new Error('this page has no window.nexus: it is not the app window')
            return window.nexus.call(method, params)
          },
          [request.method, request.params],
        ),
      }
    case 'calls':
      return { calls: coreCalls() }
    case 'core': {
      const ask = (args) => core(page, request.server ?? 'local', request.call, args)
      const args = request.args ?? {}
      try {
        return { result: await ask(args) }
      } catch (error) {
        // A call that changes state wants a key of its own, so that a retry is not done twice. One run, one key.
        if (!error.message.includes('idempotency_key_required') || args.idempotencyKey) throw error
        return { result: await ask({ ...args, idempotencyKey: `nexus-sandbox-${randomUUID()}` }) }
      }
    }
    default:
      throw new Error(`unknown request ${request.cmd}`)
  }
}

/** As dev/coreAsk.ts: a connection of the page's own, through the preload, to the engine (`local`) or Gateway (`cloud`). */
async function core(page, server, call, args) {
  return page.evaluate(
    ({ server, call, args }) =>
      new Promise((resolve, reject) => {
        const { port1, port2 } = new MessageChannel()
        const timer = setTimeout(() => reject(new Error(`${server} did not answer ${call} in 120 s`)), 120_000)
        port1.onmessage = ({ data }) => {
          const frame = JSON.parse(data)
          if (frame.hello) return port1.postMessage(JSON.stringify({ id: 1, call, args }))
          if (frame.id !== 1) return
          clearTimeout(timer)
          port1.close()
          if (frame.error) reject(new Error(JSON.stringify(frame.error)))
          else resolve(frame.ok)
        }
        window.postMessage({ kind: 'nexus:core-connect', server }, '*', [port2])
        port1.postMessage(JSON.stringify({ hello: { protocol: 2, client: { name: 'nexus-sandbox', version: '1' }, features: [] } }))
      }),
    { server, call, args },
  )
}

if (request.cmd === 'calls') {
  answer(await run(null))
  process.exit(0)
}

let browser
try {
  browser = await playwright().connectOverCDP(`http://127.0.0.1:${port}`, { timeout: 20_000 })
} catch (error) {
  fail(`the app's debugging port ${port} does not answer: ${error.message.split('\n')[0]}`)
}
try {
  const page = await appPage(browser, request.cmd === 'ready' ? (request.timeout ?? 60_000) : 10_000)
  page.setDefaultTimeout(request.timeout ?? 15_000)
  answer(await run(page))
} catch (error) {
  answer({ error: error.message.split('\n')[0] })
  process.exitCode = 1
} finally {
  // Over CDP this only lets go of the app: it closes no window and ends nothing.
  await browser.close().catch(() => {})
}
