import { strict as assert } from 'node:assert'
import type { Page } from 'playwright-core'
import type { Shots } from './shots'

// The PDF reader, on a made-up book (dev/fake/pdf.ts).

const open = async (page: Page, name = 'small-steps.pdf') => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: /^docs/ }).click()
  await page.getByRole('treeitem', { name: new RegExp(`^${name.replace('.', '\\.')}`) }).click()
  const pdf = page.getByRole('document', { name: /^PDF/ })
  await pdf.locator('.textLayer span').first().waitFor()
  await page.getByRole('button', { name: 'Sidebar', exact: true }).waitFor()
  return pdf
}
/** One that has no page to show yet. */
const press = async (page: Page, name: string) => {
  await page.getByRole('button', { name: 'Show the side pane' }).click()
  await page.getByRole('tab', { name: 'Files', exact: true }).click()
  await page.getByRole('treeitem', { name: /^docs/ }).click()
  await page.getByRole('treeitem', { name: new RegExp(`^${name.replace('.', '\\.')}`) }).click()
}
const at = { world: 'workbench', path: '/session/cs_bench' }
const wide = { size: [1600, 900] as [number, number], settings: { paneWidth: 900 } }
const slim = { size: [1280, 800] as [number, number], settings: { paneWidth: 380 } }
const goTo = async (page: Page, label: string) => {
  await page.getByRole('textbox', { name: 'Page' }).fill(label)
  await page.getByRole('textbox', { name: 'Page' }).press('Enter')
}
const view = async (page: Page, item: string) => {
  await page.getByRole('button', { name: 'View', exact: true }).click()
  await page.getByRole('menuitemcheckbox', { name: item }).click()
}
const copied = (page: Page) => page.evaluate(() => (window as unknown as { copied?: string }).copied)
/** What is copied goes here: a picture run may not read the clipboard. */
const hearCopies = (page: Page) =>
  page.evaluate(() => {
    navigator.clipboard.writeText = async (text) => void ((window as unknown as { copied?: string }).copied = text)
    const set = DataTransfer.prototype.setData
    DataTransfer.prototype.setData = function (kind, text) {
      ;(window as unknown as { copied?: string }).copied = text
      set.call(this, kind, text)
    }
  })

/** Selects from the start to the end of words of one line. */
const selectWords = async (page: Page, line: string, number: number) => {
  const box = (await page.locator(`.page[data-page-number="${number}"] .textLayer span`, { hasText: line }).first().boundingBox())!
  await page.mouse.move(box.x + 1, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2, { steps: 4 })
  await page.mouse.up()
}
/** A highlight, a passage with a note, and a note on the page of a figure. */
const withNotes = async (page: Page) => {
  const pdf = await open(page)
  await goTo(page, '2')
  await page.locator('.page[data-page-number="4"] canvas').waitFor()
  await selectWords(page, 'work is large', 4)
  await page.getByRole('toolbar', { name: 'Selection' }).getByRole('button', { name: 'Green' }).click()
  await page.getByRole('toolbar', { name: 'Selection' }).waitFor({ state: 'detached' })
  await selectWords(page, 'Figure 1.1', 4)
  await page.keyboard.press('n')
  await page.keyboard.type('Compare with the second run. Is it the same data?')
  await page.keyboard.press('Escape')
  await page.getByRole('note').getByText('Compare with').waitFor()
  return pdf
}

export default {
  notes: {
    ...at,
    ...wide,
    run: async (page) => {
      const pdf = await withNotes(page)
      // A note where the page is pressed.
      await page.getByRole('button', { name: 'Add note' }).click()
      const box = (await page.locator('.page[data-page-number="4"]').boundingBox())!
      await page.mouse.click(box.x + box.width * 0.72, box.y + box.height * 0.42)
      await page.keyboard.type('Ask Sam')
      await page.keyboard.press('Escape')
      assert.equal(await page.getByRole('note').count(), 2)
      // One step back takes it away whole, and one on brings it back.
      await pdf.focus()
      await page.keyboard.press('Control+z')
      await page.getByRole('note').getByText('Ask Sam').waitFor({ state: 'detached' })
      await page.keyboard.press('Control+Shift+z')
      await page.getByRole('note').getByText('Ask Sam').waitFor()
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('tab', { name: 'Notes' }).click()
      await page.getByRole('option').getByText('Ask Sam').waitFor()
      assert.equal(await page.getByRole('option').count(), 3)
      await page.mouse.move(5, 5)
    },
  },
  /** The bar under a selection, and the card that is typed in. */
  noteEdit: {
    ...at,
    ...wide,
    run: async (page) => {
      await withNotes(page)
      await page.getByRole('note').click()
      await page.getByRole('textbox', { name: 'Note' }).waitFor()
      await selectWords(page, 'work is large', 4)
      await page.getByRole('note').click()
      await page.getByRole('textbox', { name: 'Note' }).waitFor()
    },
  },
  selectionBar: {
    ...at,
    ...slim,
    run: async (page) => {
      await open(page)
      await goTo(page, '2')
      await selectWords(page, 'work is large', 4)
      await page.getByRole('toolbar', { name: 'Selection' }).waitFor()
    },
  },
  /** Notes after the file closed and opened: there, at the edge from another page, and unpinned. */
  notesAgain: {
    ...at,
    ...slim,
    run: async (page) => {
      await withNotes(page)
      await page.getByRole('note').click()
      await page.getByRole('toolbar', { name: 'Note', exact: true }).getByRole('button', { name: 'Unpin from page' }).click()
      await page.getByRole('button', { name: /^Unpinned notes/ }).waitFor()
      await page.waitForTimeout(1300)
      await page.getByRole('button', { name: 'Close docs/small-steps.pdf' }).click()
      await page.getByRole('treeitem', { name: /^small-steps/ }).click()
      await page.getByRole('button', { name: /^Unpinned notes/ }).click()
      await page.getByRole('note', { name: 'Note of page 2' }).getByText('Compare with').waitFor()
      await page.keyboard.press('Escape')
      await goTo(page, '20')
      await page.getByRole('button', { name: 'Note on page 2' }).waitFor()
      await page.getByRole('button', { name: /^Unpinned notes/ }).click()
      await page.waitForTimeout(300)
    },
  },
  /** The contents beside the pages, the printed number, and the way back from a jump. */
  contents: {
    ...at,
    ...wide,
    run: async (page) => {
      const pdf = await open(page)
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('treeitem', { name: /^1\.2/ }).click()
      await page.getByRole('document', { name: 'PDF, page 5, 7 of 64' }).waitFor()
      assert.equal(await page.getByRole('textbox', { name: 'Page' }).inputValue(), '5')
      await page.getByText('(7 of 64)').waitFor()
      await page.getByRole('treeitem', { name: /^1\.2/, selected: true }).waitFor()
      await pdf.focus()
      await page.keyboard.press('Alt+ArrowLeft')
      await page.getByRole('document', { name: 'PDF, page i, 1 of 64' }).waitFor()
      await page.keyboard.press('Alt+ArrowRight')
      await page.getByRole('document', { name: 'PDF, page 5, 7 of 64' }).waitFor()
      await goTo(page, 'ii')
      await page.getByRole('document', { name: 'PDF, page ii, 2 of 64' }).waitFor()
      await goTo(page, '2')
      await page.getByRole('button', { name: 'Back to page ii' }).waitFor()
      await page.locator('.page[data-page-number="4"] canvas').waitFor()
    },
  },
  /** Quotes of an answer, looked up: one there, one to look at, one made up. The first leads to its page. */
  quotes: {
    ...at,
    path: '/session/cs_book',
    ...wide,
    run: async (page) => {
      await page.getByRole('button', { name: /large at the start/ }).first().waitFor({ timeout: 40_000 })
      await page.getByText('not found in the PDF').waitFor({ timeout: 40_000 })
      await page.getByText('check on the page').waitFor()
      assert.equal(await page.locator('[data-quote]').count(), 2)
      await page.locator('[data-quote="verified"]').click()
      await page.getByRole('document', { name: 'PDF, page 2, 4 of 64' }).waitFor()
      await page.locator('[data-flash]').first().waitFor()
    },
  },
  /** Fit page and two pages show whole pages, from any place on the page that is read. */
  wholePages: {
    ...at,
    ...slim,
    run: async (page) => {
      const pdf = await open(page)
      const whole = async (number: number) => {
        await page.waitForTimeout(300)
        const [box, pane] = [await page.locator(`.page[data-page-number="${number}"]`).boundingBox(), (await pdf.boundingBox())!]
        assert.ok(box && box.y > pane.y - 2 && box.y + box.height < pane.y + pane.height + 2, `page ${number} is not whole: ${JSON.stringify({ box, pane })}`)
      }
      for (const down of [0, 40, 120]) {
        await view(page, 'Continuous scroll')
        await view(page, 'Fit width')
        await goTo(page, '2')
        await pdf.evaluate((host, by) => void (host.scrollTop += by), down)
        await page.waitForTimeout(200)
        await view(page, 'Fit page')
        await whole(4)
        await pdf.evaluate((host) => void (host.scrollTop += 30))
        await page.waitForTimeout(200)
        await view(page, 'Two pages')
        await whole(4)
        await whole(5)
        assert.equal(await page.getByRole('textbox', { name: 'Page' }).inputValue(), '2', `two pages, from ${down} down`)
      }
    },
  },
  /** Escape takes back a word that was chosen with two clicks. */
  escapeWord: {
    ...at,
    ...slim,
    run: async (page) => {
      await open(page)
      await goTo(page, '2')
      const line = page.locator('.page[data-page-number="4"] .textLayer span', { hasText: 'work is large' }).first()
      for (let n = 0; n < 3; n++) {
        await line.dblclick({ position: { x: 12, y: 4 } })
        await page.getByRole('toolbar', { name: 'Selection' }).waitFor()
        await page.keyboard.press('Escape')
        await page.getByRole('toolbar', { name: 'Selection' }).waitFor({ state: 'detached' })
        assert.equal(await page.evaluate(() => String(document.getSelection())), '')
      }
    },
  },
  /** A quote is followed once: the file opens again where it was left. */
  quoteOnce: {
    ...at,
    path: '/session/cs_book',
    ...wide,
    run: async (page) => {
      await page.locator('[data-quote="verified"]').click({ timeout: 40_000 })
      await page.getByRole('document', { name: 'PDF, page 2, 4 of 64' }).waitFor()
      await page.locator('[data-flash]').first().waitFor()
      await goTo(page, '20')
      await page.getByRole('document', { name: 'PDF, page 20, 22 of 64' }).waitFor()
      await page.waitForTimeout(1300)
      await page.getByRole('button', { name: /^Close docs\/small-steps\.pdf/ }).click()
      await page.getByRole('treeitem', { name: /^docs/ }).click()
      await page.getByRole('treeitem', { name: /^small-steps/ }).click()
      await page.getByRole('document', { name: /^PDF, page/ }).waitFor()
      await page.waitForTimeout(1000)
      await page.getByRole('document', { name: 'PDF, page 20, 22 of 64' }).waitFor()
      // Pressed again, it is followed again.
      await page.locator('[data-quote="verified"]').click()
      await page.getByRole('document', { name: 'PDF, page 2, 4 of 64' }).waitFor()
    },
  },
  /** The question about a passage waits in a side chat, unsent. */
  ask: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await goTo(page, '2')
      await selectWords(page, 'work is large', 4)
      await page.keyboard.press('Control+Alt+a')
      const box = page.locator('textarea[data-composer]').last()
      await page.waitForFunction(() => Array.from(document.querySelectorAll('textarea')).some((one) => one.value.includes('PDF: ')))
      assert.match(await box.inputValue(), /^> work is[^]*From Ada Example and Sam Sample, Small Steps, p\. 2 \(file 4\)\.\nPDF: .*docs\/small-steps\.pdf/)
    },
  },
  /** A drawing on the page and one on a card. The eraser takes one line. */
  draw: {
    ...at,
    ...wide,
    run: async (page) => {
      const pdf = await withNotes(page)
      await pdf.focus()
      await page.keyboard.press('p')
      const box = (await page.locator('.page[data-page-number="4"]').boundingBox())!
      const line = async (points: [number, number][]) => {
        await page.mouse.move(box.x + points[0]![0], box.y + points[0]![1])
        await page.mouse.down()
        for (const [x, y] of points) await page.mouse.move(box.x + x, box.y + y, { steps: 5 })
        await page.mouse.up()
      }
      await line([[120, 150], [170, 120], [230, 160], [170, 200], [118, 155]])
      await line([[235, 165], [300, 200]])
      await line([[400, 150], [460, 150]])
      const lines = () => pdf.locator('svg path').evaluateAll((all) => all.reduce((sum, one) => sum + (one.getAttribute('d')?.match(/M/g)?.length ?? 0), 0))
      assert.equal(await lines(), 3)
      await page.keyboard.press('e')
      await line([[430, 130], [430, 170]])
      assert.equal(await lines(), 2)
      await page.keyboard.press('p')
    },
  },
  /** Highlights and notes that another app left in the file. */
  importOffer: {
    ...at,
    ...slim,
    run: async (page) => {
      await open(page, 'marked.pdf')
      await goTo(page, '1')
      await page.getByText('This PDF has 4 highlights and notes from other apps.').waitFor()
      await page.waitForTimeout(400)
    },
  },
  imported: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page, 'marked.pdf')
      await goTo(page, '1')
      await page.getByRole('button', { name: 'Import', exact: true }).click()
      await page.getByRole('note').getByText('Read again before Monday').waitFor()
      assert.equal(await page.getByRole('note').count(), 3)
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('tab', { name: 'Notes' }).click()
      assert.equal(await page.getByRole('option').count(), 4)
      await page.waitForTimeout(400)
    },
  },
  /** The copy, saved and opened here: the notes are drawn by the file itself. */
  savedCopy: {
    ...at,
    ...wide,
    run: async (page) => {
      await withNotes(page)
      await page.getByRole('button', { name: 'Add note' }).click()
      const box = (await page.locator('.page[data-page-number="4"]').boundingBox())!
      await page.mouse.click(box.x + box.width * 0.72, box.y + box.height * 0.42)
      await page.keyboard.type('Ask Sam')
      await page.keyboard.press('Escape')
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('tab', { name: 'Notes' }).click()
      await page.getByRole('button', { name: 'Export notes' }).click()
      const saved = page.waitForEvent('download')
      await page.getByRole('menuitem', { name: 'Save PDF with notes…' }).click()
      const file = await saved
      assert.equal(file.suggestedFilename(), 'small-steps (with notes).pdf')
      const { copyFile, mkdir, readFile } = await import('node:fs/promises')
      const text = (await readFile(await file.path())).toString('latin1')
      assert.deepEqual([/\/Subtype ?\/Highlight/g, /\/Subtype ?\/Stamp/g].map((kind) => text.match(kind)?.length), [2, 1])
      await mkdir('out/shots/pdf', { recursive: true })
      await copyFile(await file.path(), 'out/shots/pdf/with-notes.pdf')
    },
  },
  /** At 800% the part in view is drawn as sharp as at 100%, and Control with the wheel keeps the point under the pointer. */
  zoomed: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await goTo(page, '2')
      const line = page.locator('.page[data-page-number="4"] .textLayer span', { hasText: 'Figure 1.1' })
      const box = (await line.boundingBox())!
      const [x, y] = [box.x + 4, box.y + box.height / 2]
      await page.mouse.move(x, y)
      await page.keyboard.down('Control')
      for (let n = 0; n < 18; n++) {
        await page.mouse.wheel(0, -120)
        await page.waitForTimeout(30)
      }
      await page.keyboard.up('Control')
      const now = (await line.boundingBox())!
      assert.ok(now.width > box.width * 4, 'the wheel did not zoom')
      assert.ok(Math.abs(now.y + now.height / 2 - y) < 8 && now.x <= x && now.x > x - 60, `the point moved: ${x},${y} to ${JSON.stringify(now)}`)
      await page.waitForTimeout(1500)
      // Pixels of the canvases a pixel of the screen. One of them is sharp.
      const sharp = await page.locator('.page[data-page-number="4"] canvas').evaluateAll((all) => all.map((one) => (one as HTMLCanvasElement).width / one.getBoundingClientRect().width))
      assert.ok(Math.max(...sharp) > 0.95, `blurred: ${sharp.join()}`)
    },
  },
  /** Z: the paragraph under the pointer is as wide as the view, and Z again goes back. */
  zoomToText: {
    ...at,
    ...wide,
    run: async (page) => {
      const pdf = await open(page)
      await view(page, 'Fit page')
      await goTo(page, '2')
      const line = page.locator('.page[data-page-number="4"] .textLayer span', { hasText: 'work is large' })
      await line.waitFor()
      await page.waitForTimeout(200)
      const before = (await line.boundingBox())!
      await line.hover()
      await pdf.focus()
      const pane = (await pdf.boundingBox())!
      const until = async (what: string, done: (width: number) => boolean) => {
        for (let n = 0; n < 40; n++) {
          if (done((await line.boundingBox())!.width)) return
          await page.waitForTimeout(50)
        }
        throw new Error(`${what}: ${(await line.boundingBox())!.width}`)
      }
      await page.keyboard.press('z')
      await until('did not zoom', (width) => width > pane.width * 0.6)
      await page.waitForTimeout(400)
      await page.keyboard.press('z')
      await until('did not go back', (width) => Math.abs(width - before.width) < 2)
      await page.waitForTimeout(400)
      await page.keyboard.press('z')
      await page.waitForTimeout(700)
    },
  },
  /** A narrow pane: the contents lie over the pages and close after a jump; find is as wide as the pane. */
  narrow: {
    ...at,
    ...slim,
    run: async (page) => {
      await open(page)
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('textbox', { name: 'Search the table of contents' }).fill('stop')
      await page.getByRole('treeitem', { name: /^3\.2/ }).click()
      await page.getByRole('tree', { name: 'Table of contents' }).waitFor({ state: 'detached' })
      await page.getByRole('document', { name: 'PDF, page 45, 47 of 64' }).waitFor()
      // The list is gone, and the pages have the keyboard.
      assert.equal(await page.evaluate(() => document.activeElement?.getAttribute('role')), 'document')
      await page.getByRole('button', { name: 'Sidebar', exact: true }).click()
      await page.getByRole('treeitem', { name: /^3 Learning/, selected: true }).waitFor()
    },
  },
  find: {
    ...at,
    ...slim,
    run: async (page) => {
      const pdf = await open(page)
      await pdf.focus()
      await page.keyboard.press('Control+f')
      // The word is broken by a hyphen between two pages, and is found whole nowhere else in this form.
      await page.getByRole('searchbox', { name: 'Find in this PDF' }).fill('the longest one')
      await page.getByRole('status').getByText(/^1 of \d/).waitFor()
      await page.getByRole('button', { name: 'Show matches' }).click()
      await page.keyboard.press('Control+g')
      await page.getByRole('option', { selected: true }).waitFor()
      await page.getByRole('status').getByText(/^2 of \d/).waitFor()
    },
  },
  /** A selection over a page's end: no running heads in it, and the broken word whole, with where it is from. */
  copy: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await view(page, 'Fit page')
      await goTo(page, '1')
      await page.locator('.page[data-page-number="4"] .textLayer span').first().waitFor()
      await hearCopies(page)
      const from = (await page.locator('.page[data-page-number="3"] .textLayer span', { hasText: 'weights of a net-' }).boundingBox())!
      await page.mouse.wheel(0, 400)
      await page.waitForTimeout(300)
      const start = (await page.locator('.page[data-page-number="3"] .textLayer span', { hasText: 'weights of a net-' }).boundingBox())!
      const end = (await page.locator('.page[data-page-number="4"] .textLayer span', { hasText: 'work is large' }).boundingBox())!
      assert.ok(from.y !== start.y, 'the pages did not scroll')
      await page.mouse.move(start.x + 1, start.y + start.height / 2)
      await page.mouse.down()
      await page.mouse.move(end.x + 60, end.y - 20, { steps: 4 })
      await page.mouse.move(end.x + end.width - 1, end.y + end.height / 2, { steps: 4 })
      await page.mouse.up()
      await page.keyboard.press('Control+Shift+c')
      await page.getByText('Copied with citation', { exact: true }).waitFor()
      assert.equal(
        await copied(page),
        'The step that moves the weights of a network Figure 1.1 The loss after one step, and after two. is large at the start of the training and small at its end.\n— Ada Example and Sam Sample, Small Steps, pp. 1–2',
      )
      await page.keyboard.press('Control+c')
      await page.waitForTimeout(100)
      assert.ok(!(await copied(page))!.includes('—'), 'a plain copy has a citation')
    },
  },
  /** Dark pages: pale fills stay pale, and a link shows where it goes. */
  dark: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await view(page, 'Dark')
      await goTo(page, '2')
      await page.locator('.page[data-page-number="4"] canvas[data-themed]').waitFor()
      await page.waitForTimeout(300)
    },
  },
  sepia: {
    ...at,
    ...wide,
    run: async (page) => {
      const pdf = await open(page)
      await view(page, 'Sepia')
      await view(page, 'Two pages')
      await goTo(page, '2')
      await page.locator('.page[data-page-number="4"] canvas[data-themed]').waitFor()
      await page.waitForTimeout(300)
      const overflow = await pdf.evaluate((el) => el.scrollWidth - el.clientWidth)
      assert.ok(overflow <= 1, `the two pages scroll sideways by ${overflow}px`)
    },
  },
  link: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await page.locator('.annotationLayer a').first().hover()
      await page.getByRole('tooltip').getByText('Page 2').waitFor()
    },
  },
  /** It opens where it was read, in the same way. */
  again: {
    ...at,
    ...wide,
    run: async (page) => {
      await open(page)
      await view(page, 'Sepia')
      await goTo(page, '20')
      await page.getByRole('document', { name: 'PDF, page 20, 22 of 64' }).waitFor()
      await page.waitForTimeout(1200)
      await page.getByRole('button', { name: 'Close docs/small-steps.pdf' }).click()
      await page.getByRole('treeitem', { name: /^small-steps/ }).click()
      await page.getByRole('document', { name: 'PDF, page 20, 22 of 64' }).waitFor()
      await page.locator('[data-paper="sepia"] canvas[data-themed]').first().waitFor()
    },
  },
  locked: {
    ...at,
    ...wide,
    run: async (page) => {
      await press(page, 'locked.pdf')
      await page.getByText('This PDF is password protected').waitFor()
    },
  },
  /** A wrong password asks again, the right one opens the file, and its words can be found. */
  unlocked: {
    ...at,
    ...wide,
    run: async (page) => {
      await press(page, 'locked.pdf')
      const field = page.getByLabel('Password', { exact: true })
      await field.fill('wrong')
      await field.press('Enter')
      await page.getByText("That password didn't work").waitFor()
      assert.equal(await field.inputValue(), '')
      await field.fill('user')
      await field.press('Enter')
      const pdf = page.getByRole('document', { name: /^PDF/ })
      await pdf.locator('.textLayer span').first().waitFor()
      await pdf.focus()
      await page.keyboard.press('ControlOrMeta+f')
      await page.getByRole('searchbox', { name: 'Find in this PDF' }).fill('handbook')
      await page.getByRole('status').getByText('1 of 1').waitFor()
    },
  },
  wrongPassword: {
    ...at,
    ...slim,
    run: async (page) => {
      await press(page, 'locked.pdf')
      const field = page.getByLabel('Password', { exact: true })
      await field.fill('wrong')
      await field.press('Enter')
      await page.getByText("That password didn't work").waitFor()
    },
  },
  damaged: {
    ...at,
    ...slim,
    run: async (page) => {
      await press(page, 'half.pdf')
      await page.getByText("This file isn't a PDF that can be opened").waitFor()
    },
  },
} satisfies Shots
