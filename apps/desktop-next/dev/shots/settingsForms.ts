import type { Page } from 'playwright-core'
import type { Shots } from './shots'

const submit = (handle: boolean) => ({
  path: '/settings?section=profile',
  run: async (page: Page) => {
    const writes: string[] = []
    await page.route('**/v1/people/me/handle', (route) => {
      writes.push(route.request().postDataJSON().handle)
      return route.fulfill({ json: {} })
    })
    await page.route('**/v1/profile', (route) => {
      const data = route.request().postDataJSON()
      if (data) writes.push(data.title)
      return route.fulfill({ json: { public: false, shown: false, title: data?.title ?? 'Designer', links: [] } })
    })
    const form = page.getByRole('region', { name: handle ? 'Handle' : 'Title and links' })
    const field = form.getByRole('textbox', { name: handle ? 'Handle' : 'Title', exact: true })
    await field.press('Enter')
    const value = handle ? 'sam-design' : 'Illustrator'
    await field.fill(value)
    await field.press('Enter')
    await form.getByText('Saved', { exact: true }).waitFor()
    if (writes.join() !== value) throw new Error('Expected one change to the edited section')
  },
})

export default {
  handle: submit(true),
  'handle-phone': { ...submit(true), size: [390, 844] },
  title: submit(false),
  'title-phone': { ...submit(false), size: [390, 844] },
} satisfies Shots
