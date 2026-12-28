import { expect, test } from 'vitest'
import type { Pull } from './gh'
import { settle } from './settle'

const is = (state: Pull['state']) => async () => ({ state }) as Pull

test('a merge that did not answer counts when the pull request is merged', async () => {
  const late = () => Promise.reject(new Error("The command didn't end in time."))
  await expect(settle(late, is('merged'))).resolves.toBeUndefined()
  await expect(settle(late, is('open'))).rejects.toThrow("didn't end in time")
  await expect(settle(async () => ({ code: 1, output: 'no' }), is('merged'))).rejects.toThrow('no')
})
