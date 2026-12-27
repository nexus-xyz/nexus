import { execFile } from 'node:child_process'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { promisify } from 'node:util'

// Whether commits made in Nexus sessions carry a `Co-authored-by` line for Nexus. The engine and the command line write
// it (nexus: crates/nexus-client/src/commit_trailer.rs), and both read the switch from the person's own git settings.
// On, unless it says false there.

const NAME = 'hook.nexus-commit-trailer.enabled'
const run = promisify(execFile)
const options = { encoding: 'utf8', windowsHide: true, timeout: 20_000 } as const

/** Both of git's own files of the person, as a commit reads them: not the system's, and no repository's. */
const read = (...args: string[]) =>
  run('git', ['config', ...args, '--get', NAME], { ...options, env: { ...process.env, GIT_CONFIG_NOSYSTEM: '1', GIT_DIR: join(tmpdir(), 'nexus-commit-trailer-no-repository') } }).then(({ stdout }) => stdout.trim(), () => '')

export const creditsNexus = async () => (await read('--type=bool')) !== 'false'

/** On takes the line out, so that the default holds. Answers what git says after it. */
export async function creditNexus(on: boolean): Promise<boolean> {
  await run('git', ['config', '--global', ...(on ? ['--unset', NAME] : [NAME, 'false'])], options).catch((error: { code?: unknown; stderr?: string; message: string }) => {
    // 5: there was nothing to take out.
    if (on && error.code === 5) return
    throw new Error(error.code === 'ENOENT' ? "Git isn't installed on this computer." : error.stderr?.trim() || error.message)
  })
  const now = await creditsNexus()
  // Git reads two files and changes one.
  if (on && !now) throw new Error(`Git still has ${NAME} = false in ${(await read('--show-origin')).split('\t')[0]!.replace(/^file:/, '')}. Remove it there.`)
  return now
}
