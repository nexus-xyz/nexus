import { expect, test } from 'vitest'
import { readMachineSettings } from '@shared/rest/cloud'
import { shapeOf, sizeName } from './sizes'

test('the sizes are read with what the plan has', () => {
  const read = readMachineSettings({
    size: 'large',
    sizes: [{ id: 'small', cpus: 2, memoryGb: 4, hours: 0.5, allowed: true }, { id: 'large', cpus: 8, memoryGb: 16, hours: 2, allowed: false }],
    machines: [{ id: 'cm_1', size: 'small', ranMs: 60_000 }],
    ranMs: 90_000,
  })
  expect(read).toMatchObject({ size: 'large', ranMs: 90_000, machines: [{ id: 'cm_1', size: 'small', ranMs: 60_000 }] })
  expect(read.sizes.map((one) => [sizeName(one.id), shapeOf(one), one.allowed])).toEqual([['Small', '2 CPU · 4 GB', true], ['Large', '8 CPU · 16 GB', false]])
})

test('a person who picked nothing has Auto', () => {
  expect(readMachineSettings({})).toEqual({ size: 'auto', sizes: [], machines: [], ranMs: 0 })
})
