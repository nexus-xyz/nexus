import { expect, test } from 'vitest'
import { tabOf } from './rail'

test('the page that is open marks its tab, and a page of no tab marks none', () => {
  const tabs = [
    { id: 'work', routes: ['home', 'session'] as never[] },
    { id: 'inbox', routes: ['inbox'] as never[] },
  ]
  expect(tabOf(tabs, 'session' as never)?.id).toBe('work')
  expect(tabOf(tabs, 'inbox' as never)?.id).toBe('inbox')
  expect(tabOf(tabs, 'settings' as never)).toBeUndefined()
})
