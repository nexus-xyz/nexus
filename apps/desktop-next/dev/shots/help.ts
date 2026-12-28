import type { Shots } from './shots'

export default {
  /** The docs open in the browser, from the person's menu. */
  menu: {
    run: async (page) => {
      await page.evaluate("window.opened = []; window.open = (url) => (window.opened.push(String(url)), null)")
      const person = page.getByRole('button', { name: /^Sam Example/ })
      await person.click()
      await page.getByRole('menuitem', { name: 'Docs' }).click()
      const opened = await page.evaluate<string[]>('window.opened')
      if (!opened.some((url) => url.endsWith('/docs'))) throw new Error(`Opened ${opened}`)
      await person.click()
      await page.getByRole('menuitem', { name: 'Docs' }).waitFor()
    },
  },
} satisfies Shots
