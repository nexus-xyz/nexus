import { expect, it } from 'vitest'
import { failed, useNotices } from './notices'
import { openOverlay, useOverlay } from './overlay'
import { deviceStore, resetScope } from './scope'

it('a dialog and a notice of one organization do not stay over another', () => {
  const look = deviceStore(() => ({ dark: false }))
  look.setState({ dark: true })
  openOverlay('snooze', { sessions: ['cs_1'] })
  failed("Couldn't remove the member")(new Error('No.'))
  // Learning who the person is takes nothing away that they opened meanwhile.
  resetScope(true)
  expect(useOverlay.getState().open).not.toBeNull()
  resetScope()
  expect(useOverlay.getState().open).toBeNull()
  expect(useNotices.getState()).toEqual([])
  expect(look.getState().dark).toBe(true)
})
