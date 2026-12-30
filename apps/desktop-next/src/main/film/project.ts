import { app, utilityProcess } from 'electron'
import { mkdir, readFile, realpath } from 'node:fs/promises'
import { join } from 'node:path'
import { keyOf } from './allow'
import { Pictures } from './cache'
import { realFolder } from './paths'
import { Looker } from './looker'
import type { Files } from './partition'
import { Worker, environment, type Build, type Fork } from './worker'

export const filmHome = () => join(app.getPath('userData'), 'film')

const fork: Fork = (hear, exit) => {
  const child = utilityProcess.fork(join(__dirname, 'film.js'), [], {
    env: environment(process.env), serviceName: 'Video', stdio: 'ignore',
  })
  child.on('message', hear)
  child.once('exit', exit)
  return { send: (message) => child.postMessage(message), kill: () => child.kill() }
}

let pictures: Pictures | undefined
let script: Promise<string> | undefined
export async function filesFor(folder: string, scope: string | null): Promise<Files> {
  const name = keyOf(scope, folder)
  const root = join(filmHome(), 'parts')
  await mkdir(join(root, name), { recursive: true, mode: 0o700 })
  const cache = await realFolder(await realpath(root), name)
  if (!cache) throw new Error('Invalid video cache.')
  script ??= readFile(join(__dirname, '../preload/film-page.cjs'), 'utf8')
  return { folder, cache, preload: join(__dirname, '../preload/film.cjs'), script: await script }
}

const projects = new Map<string, { worker: Worker; looker: Looker }>()

export function joinProject(files: Files, hear: Build) {
  let project = projects.get(files.cache)
  if (!project) {
    pictures ??= new Pictures(join(filmHome(), 'pictures'))
    project = { worker: new Worker(files.folder, files.cache, fork), looker: new Looker(files, pictures) }
    projects.set(files.cache, project)
  }
  const { worker, looker } = project
  worker.watch(hear)
  return {
    worker, looker,
    leave() {
      looker.cancel(hear)
      if (!worker.leave(hear)) return
      projects.delete(files.cache)
      looker.close()
    },
  }
}
