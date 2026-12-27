import { expect, it } from 'vitest'
import { takeOver, useConnection, useTakingOver } from './connection'

it('tries until the other app let go, and gives up after a minute of tries', async () => {
  useConnection.setState({ state: 'held-by-gpui', error: null }, true)
  let tries = 0
  await takeOver(async () => {
    expect(useTakingOver.getState().waiting).toBe(true)
    if (++tries === 3) useConnection.setState({ state: 'ready', error: null }, true)
  }, 0)
  expect(tries).toBe(3)
  expect(useTakingOver.getState().waiting).toBe(false)

  useConnection.setState({ state: 'held-by-gpui', error: null }, true)
  tries = 0
  await takeOver(async () => void tries++, 0, 5)
  expect(tries).toBe(5)
  expect(useTakingOver.getState().waiting).toBe(false)
})
