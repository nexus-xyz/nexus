// @vitest-environment node
import type { DocumentInitParameters } from 'pdfjs-dist/types/src/display/api'
import { expect, it, vi } from 'vitest'
import { openFailure, openPdf } from './file'

vi.mock('@/services/platform', () => ({}))
vi.mock('pdfjs-dist/build/pdf.worker.min.mjs?worker', () => ({ default: class { terminate() {} } }))
vi.mock('pdfjs-dist', async () => {
  // Use pdf.js's in-process worker in Node.
  const { getDocument, PasswordResponses, PDFDataRangeTransport } = await import('pdfjs-dist/legacy/build/pdf.mjs')
  return {
    PasswordResponses, PDFDataRangeTransport,
    PDFWorker: { create: () => ({ destroy() {} }) },
    getDocument: ({ worker: _worker, ...options }: DocumentInitParameters) => getDocument({ ...options, verbosity: 0 }),
  }
})

const { pdfOf } = await vi.importActual<{ pdfOf(pages: number): string }>('../../../../../dev/fake/pdf')
const decode = (base64: string) => Uint8Array.from(atob(base64), (letter) => letter.charCodeAt(0))
// pdfOf(1), encrypted once with qpdf --encrypt user owner 256 -- in.pdf out.pdf
const locked = decode('JVBERi0xLjcKJb/3ov4KMSAwIG9iago8PCAvRXh0ZW5zaW9ucyA8PCAvQURCRSA8PCAvQmFzZVZlcnNpb24gLzEuNyAvRXh0ZW5zaW9uTGV2ZWwgOCA+PiA+PiAvUGFnZXMgMiAwIFIgL1R5cGUgL0NhdGFsb2cgPj4KZW5kb2JqCjIgMCBvYmoKPDwgL0NvdW50IDEgL0tpZHMgWyAzIDAgUiBdIC9UeXBlIC9QYWdlcyA+PgplbmRvYmoKMyAwIG9iago8PCAvQ29udGVudHMgNCAwIFIgL01lZGlhQm94IFsgMCAwIDQyMCAyMDAgXSAvUGFyZW50IDIgMCBSIC9SZXNvdXJjZXMgPDwgL0ZvbnQgPDwgL0YxIDUgMCBSID4+ID4+IC9UeXBlIC9QYWdlID4+CmVuZG9iago0IDAgb2JqCjw8IC9MZW5ndGggODAgL0ZpbHRlciAvRmxhdGVEZWNvZGUgPj4Kc3RyZWFtCj+HDotDQYWgkFqYIheud/Tf13SIogQPFedW2FGwqP3/oQRrv2vMBQA81ptP6mnlPToQ9NVV9Csq6emgWYKJ4fXNpAOaAXT2zFxLj1tqVwJbZW5kc3RyZWFtCmVuZG9iago1IDAgb2JqCjw8IC9CYXNlRm9udCAvSGVsdmV0aWNhIC9TdWJ0eXBlIC9UeXBlMSAvVHlwZSAvRm9udCA+PgplbmRvYmoKNiAwIG9iago8PCAvQ0YgPDwgL1N0ZENGIDw8IC9BdXRoRXZlbnQgL0RvY09wZW4gL0NGTSAvQUVTVjMgL0xlbmd0aCAzMiA+PiA+PiAvRmlsdGVyIC9TdGFuZGFyZCAvTGVuZ3RoIDI1NiAvTyA8NzUwZTdkMGM0YjYzMjUxZTdkYjc5OWUwNmUwZGQzNjdkNDAyNDBhMTgwNDM1M2ZjYWE5NGM3M2JlZTFhZDQ0M2NmODNkMDJkMzNiZWUxMTBlZDRlYTE5ZjlhZDA3ZGZmPiAvT0UgPDNiNGU1YzQwYTE5YTE5YWViZjYyNjJmOTVjZTQxYWE4N2Q4MjUyYTEyMzRlOTRmNTNmYjYwNDJjZTgzMWEwODI+IC9QIC00IC9QZXJtcyA8ZmRiMTY5ZWQ0ZGMwMmU4MjcwNmExNDE5ODRjZjkzNzk+IC9SIDYgL1N0bUYgL1N0ZENGIC9TdHJGIC9TdGRDRiAvVSA8ZWNjZjNlMTFlNjUwM2EyYzRjNzRjOWM0MGEyY2E4NzQ5OWU3ZjgxNzViZTdjYjYwMThiNDE3YjRhMWZlM2IxOTYwMDEyZmY1MTlkODhiNjU4OWRkYjg2NzczNDE3MjU3PiAvVUUgPDM5OGZmMWMyYzJkZmUwYjMzZjZkYjE4ZTRkZjg2N2ZlMmEzNWQyOTg5MTQyOWY1ZDhkMzYxYmVlY2FiMmIyNWQ+IC9WIDUgPj4KZW5kb2JqCnhyZWYKMCA3CjAwMDAwMDAwMDAgNjU1MzUgZiAKMDAwMDAwMDAxNSAwMDAwMCBuIAowMDAwMDAwMTMwIDAwMDAwIG4gCjAwMDAwMDAxODkgMDAwMDAgbiAKMDAwMDAwMDMxNyAwMDAwMCBuIAowMDAwMDAwNDY3IDAwMDAwIG4gCjAwMDAwMDA1MzcgMDAwMDAgbiAKdHJhaWxlciA8PCAvUm9vdCAxIDAgUiAvU2l6ZSA3IC9JRCBbPDYwZmZhMmUwZGU4ZDc4NmQ5Y2UxYjJiOWFlZDlmNjUxPjw2MGZmYTJlMGRlOGQ3ODZkOWNlMWIyYjlhZWQ5ZjY1MT5dIC9FbmNyeXB0IDYgMCBSID4+CnN0YXJ0eHJlZgoxMDg0CiUlRU9GCg==')

async function read(bytes: Uint8Array, password?: string) {
  const file = openPdf(bytes, { password })
  try {
    return (await file.pdf).numPages
  } catch (error) {
    return openFailure(error, bytes)
  } finally {
    file.close()
  }
}

it('asks for a password and opens after three wrong attempts', async () => {
  expect(await read(locked)).toBe('password')
  for (let attempt = 0; attempt < 3; attempt++) expect(await read(locked, 'wrong')).toBe('wrong-password')
  expect(await read(locked, 'user')).toBe(1)
})

it('recognizes a PDF cut in half', async () => {
  const bytes = decode(pdfOf(1))
  expect(await read(bytes.subarray(0, bytes.length / 2))).toBe('damaged')
})

it('recognizes non-PDF bytes', async () => {
  expect(await read(Uint8Array.of(97, 7, 64, 233, 20))).toBe('not-pdf')
})

it('opens a small password-protected source after a retry', async () => {
  const { bytesSource } = await import('./source')
  const source = bytesSource(locked)
  const first = openPdf(source)
  await expect(first.pdf).rejects.toMatchObject({ name: 'PasswordException' })
  first.close()
  const next = openPdf(source, { password: 'user' })
  expect((await next.pdf).numPages).toBe(1)
  next.close()
  source.close()
})

it('rejects an empty source as damaged input', async () => {
  const { bytesSource } = await import('./source')
  const source = bytesSource(new Uint8Array())
  const file = openPdf(source)
  try {
    await expect(file.pdf).rejects.toMatchObject({ name: 'InvalidPDFException' })
  } finally {
    file.close()
    source.close()
  }
})
