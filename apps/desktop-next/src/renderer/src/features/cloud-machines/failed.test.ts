import { expect, test } from 'vitest'
import type { CloudMachine } from '@shared/rest/cloud'
import { notStarted } from './failed'

const machine = (more: Partial<CloudMachine>): CloudMachine => ({ id: 'm', name: 'Cloud', session: 'cs', title: '', state: 'sleeping', error: '', stopReason: '', ...more })

test('a start that failed says why, and what to do, whatever its machine does now', () => {
  expect(notStarted(machine({ error: 'The session did not start within 30 minutes: …', failure: { code: 'start_timed_out', step: 'setup' } }))).toMatchObject({ text: "The session didn't start within 30 minutes", detail: "The project's setup script was still running." })
  expect(notStarted(machine({ error: 'x', failure: { code: 'out_of_capacity' } })).detail).toBe('Start again in a few minutes.')
  expect(notStarted(undefined).text).toContain('its machine is gone')
})

test('words for engineers wait behind "Show details"', () => {
  const line = notStarted(machine({ error: 'Setting up acme/docs failed: npm ERR! code E404', failure: { step: 'setup' } }))
  expect(line.text).not.toContain('npm')
  expect(line.raw).toContain('npm ERR!')
})
