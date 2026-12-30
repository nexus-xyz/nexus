import { describe, expect, it } from 'vitest'
import type { Terminal } from '@shared/nexus-kit/protocol/types'
import { silentNow } from './silentState'

const NOW = Date.parse('2026-12-30T18:00:00Z')
const command = (more: Partial<Terminal>): Terminal => ({ id: 'cmd-1', kind: 'command', title: 'cargo test', state: 'running', cols: 80, rows: 24, driver: 'agent', head: 0, createdAt: '2026-12-30T17:42:00Z', ...more }) as Terminal

describe('what a silent command row says now', () => {
  it('says how long a running command has run, and that it can be stopped', () => {
    expect(silentNow(command({}), NOW)).toEqual({ word: 'Running 18m', live: true, stopping: false, failed: false })
  })

  it('says a stop on its way, and offers no second one', () => {
    expect(silentNow(command({ stopping: true }), NOW)).toMatchObject({ word: 'Stopping…', live: false, stopping: true })
  })

  it('says how it ended, and marks a failure', () => {
    expect(silentNow(command({ state: 'completed', exitCode: 101 }), NOW)).toEqual({ word: 'Exit 101', live: false, stopping: false, failed: true })
    expect(silentNow(command({ state: 'interrupted' }), NOW)).toMatchObject({ word: 'Stopped', failed: false })
  })

  it('says nothing of a command the list lost', () => {
    expect(silentNow(undefined, NOW)).toBeUndefined()
  })
})
