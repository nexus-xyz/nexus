import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { mkdir, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { _electron, type ElectronApplication, type Page } from 'playwright-core'
import electron from 'electron'
import type { Fake } from './fake/server'
import { launch } from './launch'
import { hashOf } from './hash'

// How long a session takes to open on a real engine, for `npm run perf`: a short one and one with 800 rows, as the first
// of the day and as a later one. The app starts again for each pair, for a session that was open once stays in memory.

export const engine = () => [process.env.NEXUS_HOST_BINARY, 'resources/bin/nexus-host'].flatMap((path) => (path && existsSync(path) ? [resolve(path)] : []))[0]

/** Turns, and steps in each: a step is two rows. */
const SIZES: Record<string, readonly [number, number]> = { '20 rows': [1, 10], '800 rows': [4, 100], '11,200 rows': [56, 100] }

export interface Opened {
  rows: string
  /** The first session since the app started. */
  first: boolean
  /** From the change of address to the picture with the last answer, in ms. */
  ms: number
  /** Processor time meanwhile, in ms: a busy computer moves it much less. */
  page: number
  others: number
  /** What the page got from the engine meanwhile. */
  kb: number
}

/** `rounds` starts of the app, each with a first opening and a later one. `whole`: the longest session too. */
export async function openOnEngine(host: string, fake: Fake, rounds: number, whole = false): Promise<Opened[]> {
  const bin = async (home: string) => {
    await mkdir(join(home, 'bin'))
    await writeFile(join(home, 'bin', 'claude'), `#!/bin/sh\nexec '${process.execPath}' '${join(import.meta.dirname, 'steps-agent.mjs')}' "$@"\n`, { mode: 0o755 })
    return { NEXUS_HOST_BINARY: host, PATH: `${join(home, 'bin')}:/usr/bin:/bin` }
  }
  const one = await launch(fake.at('empty'), '/', bin)
  const names = Object.keys(SIZES).filter((name) => whole || name !== '11,200 rows')
  const made = new Map<string, readonly [string, string]>()
  const { app, page, home, env } = one
  try {
    const project = join(home, 'bakery')
    await mkdir(project)
    await writeFile(join(project, 'README.md'), '# Bakery\n')
    const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', ...args], { cwd: project, stdio: 'ignore', env: { ...process.env, HOME: home } })
    git('init', '-b', 'main')
    git('add', '.')
    git('commit', '-m', 'First')
    await app.evaluate(({ dialog }, folder) => {
      dialog.showOpenDialog = () => Promise.resolve({ canceled: false, filePaths: [folder] })
    }, project)
    page.setDefaultTimeout(180_000)
    await page.getByRole('button', { name: 'Open a folder' }).click()
    await page.getByRole('main').getByRole('button', { name: 'bakery' }).waitFor()
    for (const name of names) {
      const [turns, steps] = SIZES[name]!
      await page.evaluate(() => void (location.hash = '/'))
      await page.getByText('What should we build?').waitFor()
      for (let turn = 1; turn <= turns; turn++) {
        const box = page.locator('main textarea[data-composer]:not([inert] *)')
        await box.fill(`long shift ${turn} of ${steps}`)
        await box.press('Enter')
        await page.locator('[role=log]:not([inert] *)').getByText(`marker-${turn}-${steps}`).last().waitFor()
        await page.getByRole('button', { name: 'Stop', exact: true }).waitFor({ state: 'detached' })
      }
      made.set(name, [await hashOf(page), `marker-${turns}-${steps}`])
    }
    await rest(page)
    await app.close()

    const all: Opened[] = []
    for (let round = 0; round < rounds; round++) {
      const again = await _electron.launch({ executablePath: electron as unknown as string, args: ['.'], env, timeout: 30_000 })
      try {
        const window = await again.firstWindow()
        await window.locator('html[data-ready]').waitFor({ timeout: 30_000 })
        await window.evaluate('globalThis.__name = (value) => value')
        await window.getByText('long shift').first().waitFor()
        await window.waitForTimeout(1_500)
        for (const [at, first] of [true, false].entries()) {
          const name = names[(round + at) % names.length]!
          all.push({ rows: name, first, ...(await opens(again, window, ...made.get(name)!)) })
          // Let the first session settle before measuring the next. After the second we go straight home.
          if (first) await window.waitForTimeout(3_000)
        }
        // It starts with the session that was open last.
        await rest(window)
      } finally {
        await again.close()
      }
    }
    return all
  } finally {
    await one.close()
  }
}

/** The start page, long enough for the app to know that it is where the person was. */
async function rest(page: Page) {
  await page.evaluate(() => void (location.hash = '/'))
  await page.waitForTimeout(700)
}

async function opens(app: ElectronApplication, page: Page, hash: string, words: string): Promise<Omit<Opened, 'rows' | 'first'>> {
  const spent = async () => {
    const all = await app.evaluate(({ app }) => app.getAppMetrics().map(({ type, cpu }) => [type === 'Tab', (cpu.cumulativeCPUUsage ?? 0) * 1_000] as const))
    const sum = (tab: boolean) => all.reduce((total, [is, ms]) => total + (is === tab ? ms : 0), 0)
    return [sum(true), sum(false)] as const
  }
  const before = await spent()
  const seen = await page.evaluate(
    async ([hash, words]) => {
      let got = 0
      const count = ({ data }: MessageEvent) => void (typeof data === 'string' && (got += data.length))
      const send = MessagePort.prototype.postMessage
      const known = new WeakSet<MessagePort>()
      MessagePort.prototype.postMessage = function (this: MessagePort, ...sent: Parameters<typeof send>) {
        if (typeof sent[0] === 'string' && !known.has(this)) {
          known.add(this)
          this.addEventListener('message', count)
        }
        return send.apply(this, sent)
      } as typeof send
      const from = performance.now()
      location.hash = hash
      while (!Array.from(document.querySelectorAll('[role=log]')).some((view) => !view.closest('[inert]') && view.textContent.includes(words))) await new Promise(requestAnimationFrame)
      // After this frame is drawn, and before anything else the app has to do.
      await (window as unknown as { scheduler: { postTask(run: () => void, how: object): Promise<void> } }).scheduler.postTask(() => {}, { priority: 'user-blocking' })
      const ms = performance.now() - from
      MessagePort.prototype.postMessage = send
      return { ms: Math.round(ms), kb: Math.round(got / 1024) }
    },
    [hash, words] as const,
  )
  const after = await spent()
  return { ...seen, page: Math.round(after[0] - before[0]), others: Math.round(after[1] - before[1]) }
}
