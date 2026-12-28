import { expect, test } from 'vitest'
import type { Sidebar, SidebarRow } from '@shared/view-models'
import { held } from './hold'

const row = (id: string, mark = 'idle') => ({ id, mark }) as SidebarRow
const sidebar = (...ids: SidebarRow[]) => ({ groups: [{ key: 'g', rows: ids }], snoozed: [], settled: [], archived: [], needsYou: 0 }) as unknown as Sidebar

test('rows under the pointer keep their places, say what is new, and new ones take their own', () => {
  const next = held(sidebar(row('a'), row('b'), row('c')), sidebar(row('c', 'you'), row('new'), row('a'), row('b')))
  expect(next.groups[0]!.rows.map((one) => one.id)).toEqual(['a', 'new', 'b', 'c'])
  expect(next.groups[0]!.rows[3]!.mark).toBe('you')
})
