import { createElement, lazy } from 'react'
import { renderToString } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import { Slot } from './Slot'

// A part that loads on first use once took its whole view with it while it loaded: the message box of New session
// lost its focus, and an Enter pressed then went nowhere.
vi.mock('./index', () => {
  const never = lazy(() => new Promise<never>(() => {}))
  return { slotEntries: { use: () => [{ id: 'never', slot: 'home.setup', component: never }] } }
})

it('a part that is still loading leaves what is around it in place', () => {
  const view = createElement('div', null, createElement('textarea'), createElement(Slot, { name: 'home.setup', project: 'p', agent: 'claude' }))
  expect(renderToString(view)).toContain('<textarea')
})
