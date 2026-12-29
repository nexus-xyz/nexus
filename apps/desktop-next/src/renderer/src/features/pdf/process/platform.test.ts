import { expect, it, vi } from 'vitest'
import { call } from '@/services/platform'
import { connect } from './platform'

it('strips file arguments, matches replies by id and rejects calls outside the reader', async () => {
  const send = vi.fn()
  const bridge = connect('mac', send)
  const reading = call('app.pdf.reading', { file: 'other.pdf' })
  const block = bridge.block(4)
  expect(send.mock.calls).toEqual([[{ kind: 'call', method: 'app.pdf.reading', params: {}, id: 1 }], [{ kind: 'block', id: 2, offset: 4 }]])
  bridge.answer({ kind: 'answer', id: 2, ok: true, value: new Uint8Array([7]) })
  bridge.answer({ kind: 'answer', id: 1, ok: true, value: null })
  expect(await block).toEqual(new Uint8Array([7]))
  expect(await reading).toBeNull()
  await expect(call('app.openExternal', { url: 'https://example.org' })).rejects.toThrow()
  expect(send).toHaveBeenCalledTimes(2)
})

it('keeps export busy until a valid save reply arrives', async () => {
  const send = vi.fn()
  const bridge = connect('linux', send)
  const saved = call('app.saveText', { name: 'notes.md', text: 'café' })
  expect(bridge.busy()).toBe(true)
  expect(send.mock.calls[0]![0]).toMatchObject({ method: 'app.saveFile', params: { name: 'notes.md', data: 'Y2Fmw6k=' } })
  bridge.answer({ kind: 'answer', id: 1, ok: true, value: 'yes' })
  await expect(saved).rejects.toThrow()
  expect(bridge.busy()).toBe(false)
})
