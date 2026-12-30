import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const open = async (page: Page) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('tree', { name: 'Files' }).waitFor()
}
const file = async (page: Page, ...path: string[]) => {
  for (const part of path) await page.getByRole('treeitem', { name: new RegExp(`^${part.replace('.', '\\.')}`) }).click()
}
const at = { world: 'workbench', path: '/session/cs_bench' }
const wide = { size: [1600, 900] as [number, number], settings: { paneWidth: 800 } }

export default {
  /** Ctrl+P: by name, with what was closed lately and what changed first. */
  goto: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'README.md')
      await page.getByRole('button', { name: 'Close README.md' }).click()
      await page.keyboard.press('Control+p')
      const picker = page.getByRole('dialog', { name: 'Go to file' })
      await picker.getByRole('option', { name: /README\.md.*Recently closed/ }).waitFor()
      await picker.getByRole('option', { name: /Changed/ }).first().waitFor()
    },
  },
  /** The editor's own find bar. Ctrl+F again selects the old word, so typing takes its place. */
  find: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+f')
      await page.keyboard.type('request')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+f')
      await page.keyboard.type('next')
      const find = page.getByRole('textbox', { name: 'Find in this file' })
      assert.equal(await find.inputValue(), 'next')
      await find.fill('import')
      await page.locator('.cm-searchMatch').first().waitFor()
      const bar = await find.evaluate((field) => {
        const { left, right, bottom } = field.parentElement!.parentElement!.getBoundingClientRect()
        return { left, right, bottom }
      })
      const editor = await page.locator('.cm-editor').boundingBox()
      const line = await page.locator('.cm-line').first().boundingBox()
      assert.ok(editor && bar.left > editor.x && bar.right < editor.x + editor.width, 'Keep the find bar inside the editor')
      assert.ok(line && line.y >= bar.bottom, 'Keep the first line clear of the find bar')
      await find.fill('next')
    },
  },
  /** Go to file leaves the cursor in the file, and Ctrl+W there closes its tab and keeps the pane. */
  cursor: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'README.md')
      await page.getByRole('button', { name: 'Search in the text of files' }).click()
      await page.keyboard.type('x')
      assert.equal(await page.getByRole('textbox', { name: 'Search in files' }).inputValue(), 'x')
      await page.getByRole('button', { name: 'Search in the text of files', pressed: true }).click()
      await page.getByRole('textbox', { name: 'Filter files' }).fill('')
      await page.keyboard.press('Control+p')
      await page.getByRole('combobox', { name: 'File name' }).fill('login.ts')
      await page.keyboard.press('Enter')
      await page.waitForFunction(() => !!document.activeElement?.closest('.cm-editor'))
      await page.keyboard.press('Control+w')
      await page.getByRole('tab', { name: 'login.ts' }).waitFor({ state: 'detached' })
      await page.getByRole('complementary', { name: 'Session tools' }).waitFor()
    },
  },
  tree: { ...at, run: async (page) => { await open(page); await file(page, 'src', 'auth') } },
  editor: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'src', 'auth', 'login.ts')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+Home')
      await page.keyboard.type('// edited here\n')
      await page.getByRole('button', { name: 'Save' }).waitFor()
    },
  },
  saved: {
    ...at,
    run: async (page) => {
      await open(page)
      await file(page, 'package.json')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+End')
      await page.keyboard.type(' ')
      await page.keyboard.press('Control+s')
      await page.getByRole('button', { name: 'Save' }).waitFor({ state: 'detached' })
    },
  },
  /** Unsaved words are there again after a reload. */
  restored: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'package.json')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+Home')
      await page.keyboard.type('// not saved ')
      await page.getByRole('button', { name: 'Save' }).waitFor()
      // The page is gone at once, as after a crash of it: nothing gets to ask.
      await page.evaluate("window.addEventListener('beforeunload', (e) => e.stopImmediatePropagation(), true)")
      // The pictures empty the storage on each load, so this one carries the kept words across.
      await page.addInitScript(`for (const [key, value] of JSON.parse(sessionStorage.getItem('kept') || '[]')) localStorage.setItem(key, value)`)
      await page.waitForTimeout(500)
      await page.evaluate("sessionStorage.setItem('kept', JSON.stringify(Object.entries(localStorage).filter(([key]) => key.includes('/file/'))))")
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await open(page)
      await page.locator('.cm-content', { hasText: '// not saved' }).waitFor()
      await page.getByRole('tab', { name: /package\.json/ }).getByLabel('Unsaved').waitFor()
    },
  },
  markdown: { ...at, ...wide, run: async (page) => { await open(page); await file(page, 'README.md'); await page.locator('.prose').last().waitFor() } },
  html: { ...at, ...wide, run: async (page) => { await open(page); await file(page, 'docs', 'page.html'); await page.getByText('Read-only preview').waitFor() } },
  image: { ...at, run: async (page) => { await open(page); await file(page, 'public', 'logo.png'); await page.getByRole('button', { name: 'Actual size' }).waitFor() } },
  video: { ...at, ...wide, run: async (page) => { await open(page); await file(page, 'public', 'demo.webm'); await page.locator('video').waitFor(); await page.getByText('Loading video…').waitFor({ state: 'detached' }) } },
  highlight: { ...at, ...wide, run: async (page) => { await open(page); await file(page, 'server.toml'); await page.locator('.cm-content span').first().waitFor() } },
  search: {
    ...at,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Search in the text of files' }).click()
      await page.getByRole('textbox', { name: 'Search in files' }).fill('redirect')
      await page.locator('mark').first().waitFor()
    },
  },
  /** Continuous pages with their text; zoom and a page typed. */
  pdf: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'docs', 'guide.pdf')
      await page.getByRole('document').getByText('Sign-in guide, page two').waitFor()
      await page.getByRole('button', { name: 'Zoom out' }).click()
      await page.getByRole('textbox', { name: 'Page' }).fill('2')
      await page.getByRole('textbox', { name: 'Page' }).press('Enter')
      await page.getByRole('document', { name: 'PDF, page 2 of 2' }).waitFor()
    },
  },
  /** A long file: only what is near is drawn, a word far down is found, and the keys zoom. */
  'pdf-find': {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'docs', 'handbook.pdf')
      const pdf = page.getByRole('document', { name: /^PDF/ })
      await pdf.getByText('Handbook, page 1.').waitFor()
      assert.ok((await pdf.locator('.textLayer').count()) < 30, 'every page of a long file was drawn')
      await pdf.focus()
      await page.keyboard.press('Control+f')
      await page.getByRole('searchbox', { name: 'Find in this PDF' }).fill('sourdough')
      await page.getByRole('status').getByText('1 of 2').waitFor()
      await pdf.getByText('Handbook, page 87.').waitFor()
      await page.keyboard.press('Enter')
      await pdf.getByText('Handbook, page 203.').waitFor()
      await page.getByRole('status').getByText('2 of 2').waitFor()
      const scale = await page.getByText(/^\d+%$/).innerText()
      await page.keyboard.press('Control+-')
      await page.getByText(scale, { exact: true }).waitFor({ state: 'detached' })
      await page.keyboard.press('Control+0')
      await page.getByText('100%', { exact: true }).waitFor()
    },
  },
  /** Somebody else writes the file while the person edits it: the app says so and keeps their words. */
  conflict: {
    ...at,
    ...wide,
    run: async (page) => {
      // A second writer on the page's own connection. As text: a compiled function does not run in the page.
      await page.addInitScript(`
        const Real = window.WebSocket
        window.WebSocket = class extends Real {
          send(data) {
            const frame = JSON.parse(data)
            if (frame.call === 'readSessionFile' && frame.args.path === 'package.json') {
              window.elsewhere = async () => {
                const sha = await new Promise((resolve) => {
                  this.addEventListener('message', (e) => {
                    const answer = JSON.parse(e.data)
                    if (answer.id === 900001) resolve((answer.ok ?? answer.result).sha256)
                  })
                  super.send(JSON.stringify({ id: 900001, call: 'readSessionFile', args: frame.args }))
                  setTimeout(() => resolve(''), 8000)
                })
                const args = { ...frame.args, content: '{ "name": "renamed" }', encoding: 'utf8', baseSha256: sha, idempotencyKey: 'elsewhere' }
                super.send(JSON.stringify({ id: 900002, call: 'writeSessionFile', args }))
              }
            }
            super.send(data)
          }
        }
      `)
      await page.reload()
      await page.locator('html[data-ready]').waitFor()
      await open(page)
      await file(page, 'package.json')
      await page.locator('.cm-content').click()
      await page.keyboard.press('Control+End')
      await page.keyboard.type('// mine')
      await page.evaluate('window.elsewhere()')
      // The save is refused: it would write over the other words.
      await page.keyboard.press('Control+s')
      await page.getByRole('alert').getByText('changed on disk').waitFor()
      await page.getByRole('button', { name: 'Keep both' }).waitFor()
    },
  },
  /** Unsaved words and a second press to drop them. */
  reread: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await file(page, 'package.json')
      await page.locator('.cm-content').click()
      await page.keyboard.type('x')
      await page.getByRole('button', { name: 'Read again' }).click()
      await page.getByRole('alert').getByText('Press the red button again').waitFor()
      await page.getByRole('button', { name: 'Discard changes and reload' }).waitFor()
    },
  },
  name: { ...at, size: [900, 700], run: async (page) => { await open(page); await page.getByRole('textbox', { name: 'Filter files' }).fill('log') } },
  /** Resting on a file name of an answer shows the line it names, the picture, or why there is nothing to see. */
  peek: {
    world: 'workbench',
    path: '/session/cs_names',
    run: async (page) => {
      const card = page.locator('[data-radix-popper-content-wrapper]')
      const rest = async (name: string) => {
        await page.mouse.move(2, 2)
        await card.waitFor({ state: 'detached' })
        await page.getByRole('button', { name, exact: true }).hover()
      }
      await rest('src/auth/gone.ts')
      await card.getByText("No src/auth/gone.ts in the session's folder.").waitFor()
      await rest('the demo')
      await card.getByText('Click to open this video.').waitFor()
      await rest('public/logo.png')
      await card.getByRole('img', { name: 'public/logo.png' }).waitFor()
      // The line is gone: the end of the file.
      await rest('src/auth/login.ts:90')
      await card.getByText('request.url))').waitFor()
      if (await card.locator('.bg-selected').count()) throw new Error('A line that is gone is marked')
      await rest('login.ts:12')
      await card.getByText('src/auth/login.ts').waitFor()
      await card.locator('.code-lines [style*="--sdm-c"]').first().waitFor()
      const [box, mark] = await Promise.all([card.locator('.scroll-y').boundingBox(), card.locator('.bg-selected').boundingBox()])
      const off = mark!.y + mark!.height / 2 - (box!.y + box!.height / 2)
      if (Math.abs(off) > 20) throw new Error(`The named line is ${off} px from the middle`)
    },
  },
  missing: {
    world: 'workbench',
    path: '/session/cs_names',
    run: async (page) => {
      await page.getByRole('button', { name: 'src/auth/gone.ts', exact: true }).click()
      await page.getByText('File not found', { exact: true }).waitFor()
    },
  },
  'peek-picture': {
    world: 'workbench',
    path: '/session/cs_names',
    run: async (page) => {
      await page.getByRole('button', { name: 'public/logo.png', exact: true }).hover({ timeout: 40_000 })
      await page.getByRole('img', { name: 'public/logo.png' }).waitFor()
    },
  },
} satisfies Shots
