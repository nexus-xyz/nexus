import { expect, it, vi } from 'vitest'

const save = vi.hoisted(() => vi.fn())
vi.mock('@/services/platform', () => ({ call: save, on: () => () => {}, platform: () => ({ has: {} }) }))
const { keepPayer, payerPicked } = await import('./payer')

it('a start waits for a payer that was just picked, and a refused one starts nothing', async () => {
  expect(await payerPicked()).toBe(false)
  let done = () => {}
  save.mockReturnValueOnce(new Promise<void>((resolve) => (done = resolve)))
  void keepPayer('claude', 'gateway')
  const picked = payerPicked()
  done()
  expect(await picked).toBe(true)
  expect(await payerPicked()).toBe(false)
  save.mockRejectedValueOnce(new Error('no'))
  void keepPayer('claude', 'subscription')
  await expect(payerPicked()).rejects.toThrow('no')
  // The person was told. The next start goes by what the screen shows.
  expect(await payerPicked()).toBe(false)
})
