import { expect, test, vi } from 'vitest'
import { pointIn } from './pointing'

const frame = (url: string) => ({ url, executeJavaScript: vi.fn(async () => undefined) })
test('only the frame at that address gets the script, wherever it is scrolled to', async () => {
  const [one, other] = [frame('https://pages.example/a#nx-view=1,2,3'), frame('https://pages.example/b')]
  const page = { frames: [other, one] } as never
  expect(await pointIn(page, 'https://pages.example/a')).toBe(true)
  expect(one.executeJavaScript).toHaveBeenCalledOnce()
  expect(other.executeJavaScript).not.toHaveBeenCalled()
  for (const address of ['https://pages.example/c', 'app://nexus/', 'http://pages.example/a', undefined]) expect(await pointIn(page, address)).toBe(false)
  expect(await pointIn(null, 'https://pages.example/a')).toBe(false)
})
