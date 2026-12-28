import { expect, test, vi } from 'vitest'
import { resetDay } from './format'

// A budget starts again at 00:00 UTC. West of Greenwich that moment is still the day before.
test('a reset is said by its day in UTC', () => {
  vi.stubEnv('TZ', 'America/Sao_Paulo')
  expect(resetDay('2026-12-27T00:00:00Z')).toContain('27')
})
