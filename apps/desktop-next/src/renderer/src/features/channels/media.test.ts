import { expect, it } from 'vitest'
import { MAX_FILE } from '@shared/rest/board'
import { fileSize, mediaType, previewBlob } from './media'

const image = { id: 'a', name: 'Chart.PNG', size: 12, type: 'application/octet-stream' }
const png = btoa('\x89PNG\r\n\x1a\n')
it('fills in missing media types only for previewable extensions and sizes', () => {
  expect(mediaType(image)).toBe('image/png')
  expect(mediaType({ ...image, name: 'notes', type: 'Video/MP4; codecs=avc1' })).toBe('video/mp4')
  expect(mediaType({ ...image, name: 'demo.mov' })).toBe('video/quicktime')
  expect(mediaType({ ...image, type: 'text/html' })).toBeUndefined()
  expect(mediaType({ ...image, name: 'report.svg' })).toBeUndefined()
  expect(mediaType({ ...image, size: MAX_FILE + 1 })).toBeUndefined()
  expect(fileSize(MAX_FILE)).toBe('4.0 MB')
})
it('never constructs active content based on a file name', () => {
  expect(previewBlob('image/png', { data: png, type: image.type }).type).toBe('image/png')
  expect(() => previewBlob('image/png', { data: png, type: 'text/html' })).toThrow()
  expect(() => previewBlob('image/png', { data: btoa('<svg/>'), type: 'image/png' })).toThrow()
  expect(() => previewBlob('video/mp4', { data: png, type: 'video/mp4' })).toThrow()
  expect(previewBlob('video/webm', { data: btoa('\x1a\x45\xdf\xa3'), type: 'video/webm' }).type).toBe('video/webm')
})
