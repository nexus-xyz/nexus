import { expect, it, vi } from 'vitest'
import { MAX_FILE } from './board'
import { readAttachment } from './board/calls'

it('reads a multi-part attachment up to the file limit', async () => {
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(Uint8Array.of(10, 20))
      controller.enqueue(new Uint8Array(MAX_FILE - 3))
      controller.enqueue(Uint8Array.of(30))
      controller.close()
    },
  })
  const bytes = await readAttachment(new Response(body))
  expect(bytes.length).toBe(MAX_FILE)
  expect(bytes.slice(0, 2)).toEqual(Uint8Array.of(10, 20))
  expect(bytes.at(-1)).toBe(30)
  expect(body.locked).toBe(false)
})

it.each([undefined, '1', String(MAX_FILE + 1)])('stops an oversized download with content length %s', async (size) => {
  const cancel = vi.fn()
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(new Uint8Array(MAX_FILE))
      controller.enqueue(Uint8Array.of(1))
    },
    cancel,
  })
  const headers = new Headers()
  if (size) headers.set('content-length', size)
  await expect(readAttachment(new Response(body, { headers }))).rejects.toThrow('4 MB')
  expect(cancel).toHaveBeenCalledOnce()
  expect(body.locked).toBe(false)
})
