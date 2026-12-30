import { mkdir, open, readdir, unlink } from 'node:fs/promises'
import { join } from 'node:path'
import type { FilmApi, Rect } from '@shared/contract'
import { MOST_FRAMES } from '@shared/film/messages'
import { digest, inside, regular, rootOf, stat } from './versionsFiles'

interface Pictures {
  /** A private directory in app data. */
  data: string
  project: string
  scope: string
  session: string
  picture(revision: string, frame: number, width: number, area?: Rect): Promise<string | Uint8Array | null>
}

const MONTH = 30 * 24 * 60 * 60 * 1000
const LIMIT = 8 * 1024 * 1024
const folder = '.nexus/video/notes'
const png = Buffer.from('89504e470d0a1a0a', 'hex')
const jpg = Buffer.from('ffd8ff', 'hex')
const extension = (bytes: Buffer) => bytes.subarray(0, 8).equals(png) ? 'png' : bytes.subarray(0, 3).equals(jpg) ? 'jpg' : null

async function read(file: string) {
  const handle = await regular(file)
  if (!handle) return null
  try {
    if ((await handle.stat()).size > LIMIT) throw new Error('The video note image is too large.')
    return await handle.readFile()
  } finally {
    await handle.close()
  }
}

// A repeated share can reuse our own bytes. It must never replace a file the person changed.
async function put(file: string, bytes: Buffer) {
  const handle = await open(file, 'wx', 0o600).catch((error: NodeJS.ErrnoException) => {
    if (error.code !== 'EEXIST') throw error
    return null
  })
  if (!handle) {
    if (!(await read(file))?.equals(bytes)) throw new Error('A video note file changed.')
    return
  }
  try {
    await handle.writeFile(bytes)
    await handle.sync()
  } finally {
    await handle.close()
  }
}

export function notePictures({ data, scope, session, project, picture }: Pictures) {
  if (!scope || !session) throw new Error('Missing video note account or session.')
  const directory = join(data, digest(JSON.stringify([scope, session])))
  const name = (root: string, note: string) => {
    if (typeof note !== 'string' || !/^[a-zA-Z0-9_-]{1,128}$/.test(note)) throw new Error('Invalid video note.')
    return digest(JSON.stringify([scope, session, root, note]))
  }
  // The person reads this path in their message.
  const shared = (id: string, ext: string) => folder + '/' + id.slice(0, 12) + '.' + ext
  async function privateFolder() {
    await mkdir(directory, { recursive: true, mode: 0o700 })
    return rootOf(directory)
  }

  return {
    async keepPicture({ note, revision, frame, area }: Omit<FilmApi['app.film.keepPicture']['params'], 'session'>) {
      const id = name(await rootOf(project), note)
      if (typeof revision !== 'string' || !/^[a-f0-9]{8,64}$/.test(revision) || !Number.isSafeInteger(frame) || frame < 0 || frame > MOST_FRAMES) return null
      if (area !== null && (!area || ![area.x, area.y, area.width, area.height].every((part) => Number.isFinite(part) && part >= 0 && part <= 1) ||
        !area.width || !area.height || area.x + area.width > 1 || area.y + area.height > 1)) return null
      const image = await picture(revision, frame, 1280, area ?? undefined)
      if (!image || image.length > LIMIT * 1.4) return null
      if (typeof image === 'string' && !/^data:image\/(?:png|jpeg);base64,/.test(image)) return null
      const bytes = typeof image === 'string' ? Buffer.from(image.replace(/^data:image\/(?:png|jpeg);base64,/, ''), 'base64') : Buffer.from(image)
      const ext = extension(bytes)
      if (bytes.length > LIMIT || !ext) return null
      await put(join(await privateFolder(), id), bytes)
      return shared(id, ext)
    },
    async sharePictures(notes: string[]) {
      const root = await rootOf(project)
      const ids = notes.map((note) => name(root, note))
      const from = await privateFolder()
      const paths: (string | null)[] = []
      let ready = false
      for (const id of ids) {
        const bytes = await read(join(from, id))
        const ext = bytes && extension(bytes)
        if (!bytes || !ext) {
          paths.push(null)
          continue
        }
        if (!ready) {
          const ignore = await inside(root, folder + '/.gitignore', true)
          if ((await read(ignore))?.toString().trim() !== '*') await put(ignore, Buffer.from('*\n'))
          ready = true
        }
        const path = shared(id, ext)
        await put(await inside(root, path), bytes)
        paths.push(path)
      }
      return paths
    },
    async dropPictures(notes: string[]) {
      const from = await privateFolder()
      const root = await rootOf(project)
      for (const id of notes.map((note) => name(root, note))) {
        const file = join(from, id)
        if (await stat(file)) await unlink(file)
      }
    },
  }
}

/** Run at startup. Published files belong to the project and never expire here. */
export async function sweepNotePictures(data: string, now = Date.now()) {
  if (!await stat(data)) return
  const root = await rootOf(data)
  for (const dir of await readdir(root, { withFileTypes: true })) {
    if (!dir.isDirectory() || !/^[a-f0-9]{64}$/.test(dir.name)) continue
    for (const name of await readdir(join(root, dir.name))) {
      if (!/^[a-f0-9]{64}$/.test(name)) continue
      const file = await inside(root, dir.name + '/' + name)
      const info = await stat(file)
      if (info?.isFile() && info.mtimeMs < now - MONTH) await unlink(file)
    }
  }
}
