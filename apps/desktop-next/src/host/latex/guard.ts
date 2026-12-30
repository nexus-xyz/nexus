import { constants, existsSync, realpathSync } from 'node:fs'
import { access } from 'node:fs/promises'
import { homedir } from 'node:os'
import { join } from 'node:path'

export interface Guard {
  /** `trust`: this system cannot confine it, so only a trusted folder compiles. */
  readonly needs: 'nothing' | 'trust'
  wrap(command: string[], may: { read: string[]; write: string[]; network: boolean }): string[]
}

const sandbox = '/usr/bin/sandbox-exec'

// Keep one pid through both wrappers. The limits survive a host crash.
function limited(command: string[]): string[] {
  return ['/bin/sh', '-c', 'ulimit -S -t 180 && ulimit -f 2097152 && exec "$@"', 'latex', ...command]
}

export async function guardOf(platform: NodeJS.Platform): Promise<Guard> {
  if (platform !== 'darwin' || !(await access(sandbox, constants.X_OK).then(() => true, () => false))) {
    return { needs: 'trust', wrap: platform === 'win32' ? command => command : limited }
  }
  return {
    needs: 'nothing',
    wrap(command, may) {
      const params: string[] = []
      function param(path: string) {
        const key = 'P' + params.length
        params.push('-D', key + '=' + realpathSync.native(path))
        return '(param "' + key + '")'
      }
      const program = param(command[0]!)
      const trees = (paths: string[]) => paths.map(path => '(subpath ' + param(path) + ')').join(' ')
      const fonts = join(homedir(), 'Library/Fonts')
      const profile = [
        '(version 1)',
        '(allow default)',
        '(deny process-fork process-exec file-write* file-read-data)',
        // dyld opens / as the base for openat. Only allow the directory itself.
        '(allow file-read-data (literal "/"))',
        '(allow process-exec file-read-data (literal ' + program + '))',
        '(allow file-read-data (subpath "/System") (subpath "/usr") (subpath "/Library") (subpath "/dev") (subpath "/private/etc") (subpath "/private/var/db") ' + trees(existsSync(fonts) ? [...may.read, fonts] : may.read) + ')',
        '(allow file-read-data file-write* (literal "/dev/null") ' + trees(may.write) + ')',
        may.network ? '' : '(deny network*)',
      ].join('\n')
      return limited([sandbox, ...params, '-p', profile, ...command])
    },
  }
}
