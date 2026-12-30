import { expect, it, vi } from 'vitest'
import { part } from './part'

it('keeps the replacement listener when an old stage closes on the same module', async () => {
  const code = 'module.exports = {A: () => require("react/jsx-dev-runtime").jsxDEV(() => null, {}, null, false, {fileName: "src/A.tsx"})}'
  const source = part(code, 'test.js', null, 'A', undefined, { name: 'A', file: 'src/A.tsx' })
  const vendor = 'data:text/javascript,' + encodeURIComponent('export default {"react/jsx-runtime": {jsx: () => null}}')
  const url = 'data:text/javascript;base64,' + Buffer.from(source.replace('/parts/test.js', vendor)).toString('base64')
  const module = await import(/* @vite-ignore */ url)
  const old = vi.fn()
  const next = vi.fn()
  const releaseOld = module.listen(old)
  const releaseNext = module.listen(next)
  releaseOld()
  module.default()
  expect(old).not.toHaveBeenCalled()
  expect(next).toHaveBeenCalledOnce()
  releaseNext()
  module.default()
  expect(next).toHaveBeenCalledOnce()
})
