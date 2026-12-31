import { expect, test, vi } from 'vitest'
import { menuFactsNow, menusChanged, watchMenuFacts } from './index'

// An open menu draws its items again when what their `when` reads changes (features/menus/EntryItems.tsx).

test('a change reaches each open menu once, and none after it closed', () => {
  const open = vi.fn()
  const stop = watchMenuFacts(open)
  const before = menuFactsNow()
  menusChanged()
  expect(open).toHaveBeenCalledTimes(1)
  expect(menuFactsNow()).toBe(before + 1)
  stop()
  menusChanged()
  expect(open).toHaveBeenCalledTimes(1)
})
