import { expect, test } from 'vitest'
import { isPushDenied } from './PushDenied'

const F1 = "nexus-host: Could not register the GitHub credential with the running host.\nfatal: could not read Username for 'https://github.com/nexus-xyz/nexus.git': terminal prompts disabled"

test('only a machine without the GitHub sign-in gets the plain words', () => {
  expect(isPushDenied(new Error(F1))).toBe(true)
  expect(isPushDenied(new Error('! [rejected] (non-fast-forward)\nerror: failed to push some refs'))).toBe(false)
  expect(isPushDenied(new Error("fatal: could not read Username for 'https://github.com/a/b.git'"))).toBe(false)
  expect(isPushDenied(null)).toBe(false)
})
