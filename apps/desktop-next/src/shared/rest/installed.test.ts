import { expect, it, vi } from 'vitest'
import type { Rest } from './api'
import calls from './catalog/calls'

it('keeps unpublished items and requires a newer release before offering an update', async () => {
  const item = { handle: 'ada', slug: 'reports', version: 3, updateAvailable: true }
  const rest = { get: async () => ({ items: [item, { ...item, slug: 'two', latestVersion: 4 }, { ...item, slug: 'three', latestVersion: 2 }] }), delete: vi.fn() } as unknown as Rest
  expect(await calls['catalog.installed']!(undefined, rest)).toMatchObject([
    { slug: 'two', update: true }, { slug: 'reports', update: false }, { slug: 'three', update: false },
  ])
  await calls['catalog.uninstall']!(item, rest)
  expect(rest.delete).toHaveBeenCalledWith('/v1/catalog/ada/reports/install')
})
