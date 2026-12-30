import { describe, expect, it } from 'vitest'
import { silentOf } from './silent'

const OLD = 'The watched command "cargo test" (cmd-1) has printed nothing for 15 min; it may be hung. Check it with terminal_read, or stop it with terminal_stop.'

describe('the silent command a notice tells of', () => {
  it('reads the kind the engine gives it, whatever its words say', () => {
    const kind = { type: 'silent', id: 'cmd-1', name: 'gh api repos/x/pages', minutes: 15, last: ':', delivered: true }
    expect(silentOf(kind, 'Reworded.')).toEqual({ id: 'cmd-1', name: 'gh api repos/x/pages', minutes: 15, last: ':', delivered: true, why: undefined })
  })

  it('says why a kinded notice did not reach the agent', () => {
    const kind = { type: 'silent', id: 'cmd-1', name: '', minutes: 15, delivered: false }
    expect(silentOf(kind, 'No output from cmd-1 for 15 min. The agent was not told: the session is halted')).toMatchObject({ delivered: false, why: 'the session is halted', last: undefined })
  })

  it('reads the words of a notice from before the kind', () => {
    expect(silentOf({}, OLD)).toEqual({ id: 'cmd-1', name: 'cargo test', minutes: 15, delivered: true, why: undefined })
    expect(silentOf({}, 'The watched command cmd-2 has printed nothing for 30 min; it may be hung. Check it with terminal_read, or stop it with terminal_stop.')).toMatchObject({ id: 'cmd-2', name: '', minutes: 30 })
    expect(silentOf({}, `${OLD} The agent was not told: no room`)).toMatchObject({ delivered: false, why: 'no room' })
  })

  it('leaves every other notice alone', () => {
    expect(silentOf({}, 'Compacted the conversation.')).toBeUndefined()
    expect(silentOf({ type: 'watch', id: 'cmd-1' }, OLD)).toBeUndefined()
    expect(silentOf({ type: 'silent', name: 'no id', minutes: 15 }, '')).toBeUndefined()
  })
})
