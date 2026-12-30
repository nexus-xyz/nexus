import assert from 'node:assert/strict'
import { mkdir, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { Checks } from './lab'

export const recovery = {
  'the crash note keeps its question when filled': {
    env: async (home) => {
      await mkdir(join(home, 'electron'), { recursive: true })
      await writeFile(join(home, 'electron', 'last-crash.json'), JSON.stringify({ name: 'Error', message: 'Test', occurredAt: new Date().toISOString(), appVersion: '1' }))
      return {}
    },
    run: async ({ page }) => {
      const question = 'What were you doing? (optional)'
      await page.getByRole('textbox', { name: question }).fill('Opening a session')
      assert.ok(await page.getByText(question, { exact: true }).isVisible())
      await page.getByRole('button', { name: "Don't send" }).click()
    },
  },
  'the recovery card leaves room for the last focus outline': {
    env: async (home) => {
      await mkdir(join(home, 'electron'), { recursive: true })
      const sessions = [{ id: 'cs_docs', title: 'Rewrite the quick start', project: 'pr_docs' }]
      await writeFile(join(home, 'electron', 'restart.json'), JSON.stringify({ version: 'older', sessions }))
      return {}
    },
    run: async ({ page }) => {
      const card = page.getByRole('region', { name: 'Continue your agents' })
      await card.getByRole('button', { name: 'Open', exact: true }).focus()
      await page.keyboard.press('Tab')
      const last = card.getByRole('button', { name: 'Continue', exact: true })
      assert.ok(await last.evaluate((el) => {
        const style = getComputedStyle(el)
        const ring = parseFloat(style.outlineWidth) + parseFloat(style.outlineOffset)
        const body = el.closest('ul')!.parentElement!.getBoundingClientRect()
        const button = el.getBoundingClientRect()
        return el.matches(':focus-visible') && ring > 0 && body.right - button.right >= ring && body.bottom - button.bottom >= ring
      }))
    },
  },
} satisfies Checks
