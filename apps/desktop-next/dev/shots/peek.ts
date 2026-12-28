import type { Shots } from './shots'

export default {
  /** Resting on a sidebar row says what the row has no room for. */
  peek: {
    world: 'workbench',
    path: '/session/cs_bench',
    run: async (page) => {
      // The list still moves down while its other parts come, and then the pointer is on another row.
      await page.getByText("Ana Souza's session").first().waitFor()
      await page.getByRole('complementary').or(page.locator('body')).first().getByText('Add a dark theme').first().hover()
      await page.getByText('Claude Code', { exact: false }).last().waitFor()
    },
  },
} satisfies Shots
