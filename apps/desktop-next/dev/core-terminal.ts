import type { ElectronApplication, Locator, Page } from 'playwright-core'

// The steps of `npm run core:check` for the person's shells: keys, the clipboard, scrolling and the end of a shell, on a
// real shell, which the fake does not have.

interface Context {
  app: ElectronApplication
  page: Page
  /** The terminals under the session. */
  panel: Locator
  open(): Promise<void>
  until(check: () => Promise<boolean> | boolean, what: string): Promise<void>
}

export function terminalSteps({ app, page, panel, open: show, until }: Context): Record<string, () => Promise<unknown>> {
  const rows = panel.locator('.xterm-rows')
  const shown = () => rows.innerText()
  const has = (text: string | RegExp) => until(async () => (typeof text === 'string' ? (await shown()).includes(text) : text.test(await shown())), `the terminal does not show ${String(text)}`)
  const run = async (line: string) => {
    await page.keyboard.type(line)
    await page.keyboard.press('Enter')
  }
  const clipboard = () => app.evaluate(({ clipboard }) => clipboard.readText())
  const open = async () => {
    await show()
    await panel.locator('.xterm').click()
  }

  return {
    'in a shell: keys in application mode, Ctrl+C, and the clipboard': async () => {
      await open()
      // The program asks for application cursor keys, and prints what reaches it.
      await run("clear; printf '\\033[?1h'; echo ready-$((1+0)); cat -v")
      await has(/^ready-1/m)
      await page.keyboard.press('ArrowUp')
      await page.keyboard.press('Control+ArrowLeft')
      await page.keyboard.press('Enter')
      await has('^[OA^[[1;5D')
      await page.keyboard.press('Control+c')
      await run("printf '\\033[?1l'; clear; echo copy-$((1+1))-me")
      await has(/^copy-2-me/m)
      // A double click takes the word, a triple click the line.
      const line = rows.locator(':scope > div').filter({ hasText: /^copy-2-me/ })
      await app.evaluate(({ clipboard }) => clipboard.clear())
      // The mouse itself: xterm redraws its rows, which a click on the row would wait out.
      const box = (await line.boundingBox())!
      await page.mouse.click(box.x + 12, box.y + box.height / 2, { clickCount: 3 })
      await page.keyboard.press('Control+Shift+C')
      await until(async () => (await clipboard()).trim() === 'copy-2-me', 'Ctrl+Shift+C did not copy the line')
      await app.evaluate(({ clipboard }) => clipboard.writeText('echo pasted-$((2+3))'))
      await page.keyboard.press('Control+Shift+V')
      await page.keyboard.press('Enter')
      await has('pasted-5')
    },
    'in a shell: the wheel scrolls back, and goes to a full-screen program as arrows': async () => {
      await open()
      await run('clear; seq 1000 1200')
      await has('1200')
      // The typed command names the last line too, so it is there before the lines are.
      await until(async () => !(await shown()).includes('1005') && (await shown()).includes('1199'), 'the first lines are still on the screen')
      await panel.locator('.xterm').hover()
      const wheelTo = (delta: number, text: string) =>
        until(async () => {
          for (let i = 0; i < 10; i++) await page.mouse.wheel(0, delta)
          return (await shown()).includes(text)
        }, `the wheel does not reach ${text}`)
      await wheelTo(-600, '1005')
      await wheelTo(600, '1200')
      // In the other screen there is nothing to scroll back to: the program gets arrow keys.
      await run("clear; printf '\\033[?1049h'; echo ready-$((1+1)); cat -v")
      await has('ready-2')
      await page.mouse.wheel(0, -200)
      await has('^[[A')
      await page.keyboard.press('Enter')
      await page.keyboard.press('Control+c')
      await run("printf '\\033[?1049l'")
    },
    'a shell that ended says how, and Enter starts another': async () => {
      await open()
      await run('exit 3')
      const ended = panel.getByRole('button', { name: 'It exited with code 3. Press Enter to start a new one.' })
      await ended.waitFor()
      await ended.press('Enter')
      await ended.waitFor({ state: 'detached' })
      await panel.locator('.xterm').click()
      await run('echo again-$((3+4))')
      await has('again-7')
    },
  }
}
