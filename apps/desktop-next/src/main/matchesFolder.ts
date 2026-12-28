import { execFile } from 'node:child_process'
import { promisify } from 'node:util'

const run = promisify(execFile)

/** Compare only the repository name. Neither credentials in a remote nor git's errors leave this process. */
export function matchesRemote(remote: string, names: readonly string[]) {
  const match = /^(?:(?:https?|ssh|git):\/\/(?:[^/@]+@)?github\.com(?::\d+)?\/|git@github\.com:)([\w.-]+\/[\w.-]+?)\/?$/i.exec(remote.trim())
  const name = match?.[1]?.replace(/\.git$/i, '').toLowerCase()
  return !!name && names.some((one) => one.toLowerCase() === name)
}

export async function matchesFolder(folder: string, names: readonly string[]) {
  try {
    const { stdout } = await run('git', ['-C', folder, '--git-dir=.git', 'config', '--local', '--no-includes', '--get', 'remote.origin.url'], { timeout: 5000, windowsHide: true })
    return matchesRemote(stdout, names)
  } catch {
    return false
  }
}
