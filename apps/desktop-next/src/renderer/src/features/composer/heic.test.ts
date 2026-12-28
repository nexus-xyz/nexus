import { afterEach, expect, it, vi } from 'vitest'

const converted = vi.hoisted(() => ({ answer: null as ArrayBuffer | null, asked: 0 }))
vi.mock('@/services/platform', () => ({
  call: async (method: string) => {
    if (method !== 'app.jpegOf') return null
    converted.asked++
    return converted.answer
  },
  platform: () => ({ has: {} }),
}))
vi.mock('@/models/notices', () => ({ notify: () => {} }))
vi.mock('@/models/sessions', () => ({ knownSession: () => undefined, filesOfStart: (box: string) => box, useCloudStarts: { subscribe: () => () => {} } }))

const { addFiles, asJpeg, filesOf } = await import('./files')

// Chromium cannot draw HEIC.
vi.stubGlobal('createImageBitmap', () => Promise.reject(new Error('cannot decode')))
vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: () => 'blob:preview', revokeObjectURL: () => {} }))
afterEach(() => {
  converted.answer = null
  converted.asked = 0
})

const heic = (name = 'Screenshot 2026-12-28 at 12.49.58\u202fp.m..heic') => new File([new Uint8Array([0, 0, 0, 24, 102, 116, 121, 112])], name, { type: 'image/heic' })

it('a HEIC picture is attached as a JPEG, with a preview', async () => {
  converted.answer = new Uint8Array([0xff, 0xd8, 0xff, 0xd9]).buffer
  await addFiles('shot', [heic()])
  const [one] = filesOf('shot')
  expect(one).toMatchObject({ name: 'Screenshot 2026-12-28 at 12.49.58\u202fp.m..jpg', type: 'image/jpeg', size: 4, preview: 'blob:preview' })
})

it('a HEIC picture that cannot be read stays a file, with no broken preview', async () => {
  await addFiles('unread', [heic('photo.HEIF')])
  const [one] = filesOf('unread')
  expect(converted.asked).toBe(1)
  expect(one).toMatchObject({ name: 'photo.HEIF', type: 'image/heic' })
  expect(one!.preview).toBeUndefined()
})

it('a picture that is not HEIC is not converted', async () => {
  const png = new File(['x'], 'a.png', { type: 'image/png' })
  expect(await asJpeg(png)).toBe(png)
  expect(converted.asked).toBe(0)
})
