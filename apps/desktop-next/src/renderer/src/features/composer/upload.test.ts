import { expect, it, vi } from 'vitest'
import types from '@shared/nexus-kit/protocol/types.ts?raw'

const uploads = vi.hoisted(() => [] as string[])
const said = vi.hoisted(() => [] as string[])
/** The pieces that arrived. The server takes at most 512 KiB of a file in one, before base64, and says these words. */
const pieces = vi.hoisted(() => [] as { data: Uint8Array; done: boolean }[])
vi.mock('@/services/platform', () => ({ call: async () => null, platform: () => ({ has: {} }) }))
vi.mock('@/models/notices', () => ({ notify: (title: string) => said.push(title) }))
vi.mock('@/models/change', () => ({
  ask: async (server: string, _: string, { session, data, done }: { session: string | null; data: string; done: boolean }) => {
    const bytes = Uint8Array.from(atob(data), (char) => char.charCodeAt(0))
    if (bytes.length > 512 * 1024) throw new Error('A chunk is base64 of at most 512 KiB.')
    uploads.push(`${server} ${session}`)
    pieces.push({ data: bytes, done })
    return { attachment: done ? `${server}-file` : null }
  },
}))
vi.mock('@/models/sessions', () => ({ knownSession: () => undefined, filesOfStart: (box: string) => box, useCloudStarts: { subscribe: () => () => {} } }))

const { addFiles, filesOf, giveFiles, MAX_FILE, sendFile, upload, UPLOAD_CHUNK } = await import('./files')

it('a file goes to the server that the message goes to, and once to each', async () => {
  await addFiles('home', [new File(['hello'], 'notes.txt', { type: 'text/plain' })])
  const ids = async (server: 'local' | 'cloud') => (await upload('home', server, null)).ids
  expect([await ids('local'), await ids('local'), await ids('cloud')]).toEqual([['local-file'], ['local-file'], ['cloud-file']])
  expect(uploads).toEqual(['local null', 'cloud null'])
})

it('says once why files are refused, however many there are', async () => {
  await addFiles('many', Array.from({ length: 13 }, (_, i) => new File(['x'], `${i}.txt`)))
  expect(filesOf('many')).toHaveLength(10)
  expect(said).toEqual(['A message can have up to 10 files.'])
})

it('a message takes the files it was sent with, and one added meanwhile stays', async () => {
  await addFiles('late', [new File(['a'], 'a.txt')])
  const { files, sent } = await upload('late', 'local', 's')
  await addFiles('late', [new File(['b'], 'b.txt')])
  sent()
  expect(filesOf('late').map(({ name }) => name)).toEqual(['b.txt'])
  // Back in the box, the server has it already: no bytes are needed.
  const before = [...uploads]
  giveFiles('back', files)
  expect((await upload('back', 'local', 's')).ids).toEqual(['local-file'])
  expect(uploads).toEqual(before)
})

const hash = async (bytes: Uint8Array<ArrayBuffer>) => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)).join()
function noise(size: number) {
  const bytes = new Uint8Array(size)
  for (let at = 0; at < size; at += 65_536) crypto.getRandomValues(bytes.subarray(at, at + 65_536))
  return bytes
}
/** What the server has of the last upload, put together. */
async function arrived() {
  const all = pieces.splice(0)
  expect(all.map(({ done }) => done)).toEqual(all.map((_, at) => at === all.length - 1))
  return { count: all.length, hash: await hash(new Uint8Array(await new Blob(all.map(({ data }) => data as Uint8Array<ArrayBuffer>)).arrayBuffer())) }
}

it.each([
  ['511 KiB', 511 * 1024, 1],
  ['512 KiB', 512 * 1024, 1],
  ['513 KiB', 513 * 1024, 2],
  ['several pieces', 1_700_000, 4],
  ['the most a cloud session takes', 5 * 1024 * 1024, 10],
  ['the most any message takes', MAX_FILE, 200],
])('a file of %s arrives whole', { timeout: 60_000 }, async (_, size, count) => {
  pieces.length = 0
  const bytes = noise(size)
  await sendFile('cloud', 's', { name: 'data.csv', type: 'text/csv', size, file: new Blob([bytes]) })
  expect(await arrived()).toEqual({ count, hash: await hash(bytes) })
})

it('a picture as large as a camera makes it arrives whole, also when it cannot be made smaller', async () => {
  vi.stubGlobal('createImageBitmap', () => Promise.reject(new Error('unreadable')))
  pieces.length = 0
  const bytes = noise(4_200_000)
  await addFiles('camera', [new File([bytes], 'IMG_2041.jpg', { type: 'image/jpeg' })])
  await upload('camera', 'cloud', 's')
  expect(await arrived()).toEqual({ count: 9, hash: await hash(bytes) })
  vi.unstubAllGlobals()
})

it('the piece is as large as the protocol says, and no larger', () => {
  const [, args] = /type UploadAttachmentArgs = \{(.*?)\n\};/s.exec(types)!
  expect(UPLOAD_CHUNK).toBe(Number(/At most (\d+) KiB before encoding/.exec(args!)![1]) * 1024)
})
