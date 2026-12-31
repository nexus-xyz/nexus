import assert from 'node:assert/strict'
import type { Page } from 'playwright-core'
import nexus from './nexus'
import type { Shots } from './shots'

async function paired(page: Page) {
  await nexus.edit.run(page)
  const card = page.getByRole('group', { name: 'Edit before it goes' })
  const cancel = await card.getByRole('button', { name: 'Cancel' }).boundingBox()
  const save = await card.getByRole('button', { name: 'Save changes' }).boundingBox()
  assert.ok(cancel && save && cancel.y === save.y, 'Keep Cancel beside Save changes')
  await card.getByText('Nothing is sent yet. Nexus asks for your approval again.').waitFor()
}

function edit(how: 'click' | 'enter' | 'lines') {
  return async (page: Page) => {
    await paired(page)
    const field = page.getByRole('textbox', { name: how === 'lines' ? 'Message' : 'Subject', exact: true })
    const save = page.getByRole('button', { name: 'Save changes' })
    const card = page.getByRole('group', { name: 'Edit before it goes' })
    const recipient = card.locator('input').first()
    const address = await recipient.inputValue()
    await recipient.fill('')
    if (how === 'click') await save.click()
    else await recipient.press('Enter')
    await card.getByRole('alert').waitFor({ timeout: 3000 })
    await recipient.fill(address)
    await field.fill('New review date')
    await field.dispatchEvent('keydown', { key: 'Enter', isComposing: true, ctrlKey: true })
    await field.dispatchEvent('keydown', { key: 'Enter', repeat: true, ctrlKey: true })
    if (how === 'lines') {
      await field.press('Enter')
      assert.ok((await field.inputValue()).includes('\n'))
    }
    assert.ok(await save.isEnabled())
    if (how === 'click') await save.click()
    else await field.press(how === 'lines' ? 'ControlOrMeta+Enter' : 'Enter')
    await page.getByText('You edited this.', { exact: false }).waitFor({ timeout: 4000 })
    await page.getByRole('region', { name: 'What Nexus would do' }).getByText('New review date').waitFor()
    await page.getByRole('button', { name: 'Decline' }).waitFor()
  }
}

export default {
  paired: { ...nexus.edit, size: [760, 800], run: paired },
  click: { ...nexus.edit, size: [760, 800], run: edit('click') },
  enter: { ...nexus.edit, size: [760, 800], run: edit('enter') },
  lines: { ...nexus.edit, run: edit('lines') },
  purchase: {
    ...nexus.purchase,
    run: async (page) => {
      await nexus.purchase.run(page)
      const facts = page.getByRole('region', { name: 'What Nexus would do' })
      assert.equal(await facts.getByText('Amount', { exact: true }).count(), 1)
      assert.equal(await facts.getByText('Figma', { exact: true }).count(), 1)
      assert.ok(await facts.getByText('$540.00').isVisible())
    },
  },
  actions: {
    ...nexus.write,
    run: async (page) => {
      await nexus.write.run(page)
      const edit = (await page.getByRole('button', { name: 'Edit', exact: true }).boundingBox())!
      const decline = (await page.getByRole('button', { name: 'Decline', exact: true }).boundingBox())!
      assert.ok(decline.x - edit.x - edit.width <= 12, 'Edit stays with Decline')
    },
  },
} satisfies Shots
