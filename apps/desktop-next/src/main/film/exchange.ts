import { spawn } from 'node:child_process'
import type { FileHandle } from 'node:fs/promises'

// A single request is in flight. Only data crosses stdin. The Mac reader
// receives ASCII so a partial read cannot split a UTF-8 character.
const mac = String.raw`
ObjC.import('Foundation')
ObjC.bindFunction('renamex_np', ['int', ['char *', 'char *', 'unsigned int']])
ObjC.bindFunction('copyfile', ['int', ['char *', 'char *', 'void *', 'unsigned int']])
ObjC.bindFunction('listxattr', ['long', ['char *', 'void *', 'unsigned long', 'int']])
ObjC.bindFunction('getxattr', ['long', ['char *', 'char *', 'void *', 'unsigned long', 'unsigned int', 'int']])
function attributes(a, b) {
  const ACL = 1, XATTR = 4, CHECK = 1 << 16
  const acl = $.copyfile(a, b, null, CHECK | ACL)
  const size = Number($.listxattr(a, null, 0, 0))
  if (acl < 0 || size < 0) return 'N'
  // The system owns provenance. A list of names includes one NUL per name.
  const system = 'com.apple.provenance'
  const onlySystem = size === system.length + 1 && $.getxattr(a, system, null, 0, 0, 0) >= 0
  const flags = (acl & ACL) | (size && !onlySystem ? XATTR : 0)
  if (!flags) return 'E'
  return $.copyfile(a, b, null, flags) === 0 ? 'Y' : 'N'
}
function run() {
  const input = $.NSFileHandle.fileHandleWithStandardInput
  const answer = s => $.NSFileHandle.fileHandleWithStandardOutput.writeData($(s).dataUsingEncoding($.NSUTF8StringEncoding))
  answer('R')
  let line = ''
  for (;;) {
    const bytes = input.availableData
    if (Number(bytes.length) === 0) return
    line += ObjC.unwrap($.NSString.alloc.initWithDataEncoding(bytes, $.NSUTF8StringEncoding))
    if (!line.endsWith('\n')) continue
    const [a,b,metadata] = JSON.parse(line).map(decodeURIComponent)
    answer(metadata ? attributes(a, b) : $.renamex_np(a, b, 0x02 | 0x10) === 0 ? 'Y' : 'N')
    line = ''
  }
}
`
export const linux = `
import ctypes, json, os, sys, urllib.parse
swap = ctypes.CDLL(None).renameat2
print('R', end='', flush=True)
for line in sys.stdin:
    a, b, *metadata = [os.fsencode(urllib.parse.unquote(s)) for s in json.loads(line)]
    try:
        if metadata:
            names = [n for n in os.listxattr(a) if n.startswith('user.') or n == 'system.posix_acl_access']
            for name in names:
                os.setxattr(b, name, os.getxattr(a, name))
            result = 'Y' if names else 'E'
        else:
            result = 'Y' if swap(-100, a, -100, b, 2) == 0 else 'N'
    except OSError:
        result = 'N'
    print(result, end='', flush=True)
`

export function startExchange() {
  const child = process.platform === 'darwin'
    ? spawn('/usr/bin/osascript', ['-l', 'JavaScript', '-e', mac])
    : spawn('/usr/bin/python3', ['-IS', '-c', linux])
  let pending: ((reply: string) => void) | undefined
  const stop = () => {
    pending?.('')
    child.stdin.destroy()
    if (child.exitCode === null && !child.killed) child.kill('SIGKILL')
  }
  child.once('error', stop)
  const closed = new Promise<void>((resolve) => child.once('close', () => {
    pending?.('')
    resolve()
  }))
  child.stdin.on('error', stop)
  child.stdout.on('data', (chunk: Buffer) => pending?.(chunk.toString()))
  function answer() {
    return new Promise<string>((resolve) => {
      const timer = setTimeout(stop, 3000)
      pending = (reply) => {
        pending = undefined
        clearTimeout(timer)
        resolve(reply)
      }
    })
  }
  const ready = answer()
  return {
    child, stop, closed,
    async request(names: string[]) {
      if (await ready !== 'R' || child.killed || !child.stdin.writable) return ''
      const result = answer()
      child.stdin.write(JSON.stringify(names.map(encodeURIComponent)) + '\n')
      return result
    },
  }
}

let helper: ReturnType<typeof startExchange> | undefined
let idle: NodeJS.Timeout | undefined
const watching = new Set<object>()
let tail = Promise.resolve()
function stop() {
  clearTimeout(idle)
  helper?.stop()
  helper = undefined
}
function rest() {
  clearTimeout(idle)
  idle = setTimeout(stop, 10_000)
  idle.unref()
}

export function watchExchange(owner: object, visible: boolean) {
  if (!visible) {
    watching.delete(owner)
    if (!watching.size) void tail.then(() => { if (!watching.size) stop() })
  } else if (!watching.has(owner) && ['darwin', 'linux'].includes(process.platform)) {
    watching.add(owner)
    if (!helper) {
      helper = startExchange()
      rest()
    }
  }
}

// A lost reply can mean either outcome. Check both inodes before retrying.
export function exchange(file: string, other: string, outcome: () => Promise<'swapped' | 'original' | 'unknown'>) {
  const names = [file, other].map((path) => path.replace('/proc/self/', '/proc/' + process.pid + '/'))
  return request(names, outcome).then(() => {})
}

// Both handles must stay open. A renamed path cannot redirect a metadata write.
export async function copyAttributes(from: FileHandle, to: FileHandle): Promise<'copied' | 'empty' | 'unavailable'> {
  if (process.platform !== 'darwin' && process.platform !== 'linux') return 'unavailable'
  async function name(handle: FileHandle) {
    const info = await handle.stat({ bigint: true })
    if (!info.isFile() || info.nlink !== 1n) throw new Error('Not a single regular file.')
    return process.platform === 'darwin' ? '/.vol/' + info.dev + '/' + info.ino : '/proc/' + process.pid + '/fd/' + handle.fd
  }
  try {
    const names = await Promise.all([name(from), name(to)])
    if (names[0] === names[1]) return 'unavailable'
    return await request([...names, 'attributes'])
  } catch {
    return 'unavailable'
  }
}

function request(names: string[], outcome?: () => Promise<'swapped' | 'original' | 'unknown'>) {
  const run = tail.then(async (): Promise<'copied' | 'empty'> => {
    clearTimeout(idle)
    try {
      for (let attempt = 0; attempt < 2; attempt++) {
        helper ??= startExchange()
        const reply = await helper.request(names)
        if (reply === 'Y') return 'copied'
        if (!outcome && reply === 'E') return 'empty'
        if (reply === 'N') break
        // A timed-out syscall may still be finishing. Reconcile only after exit.
        const closed = helper.closed
        stop()
        await closed
        // Repeating a metadata copy on pinned handles is idempotent.
        if (!outcome) continue
        const state = await outcome()
        if (state === 'swapped') return 'copied'
        if (state !== 'original') break
      }
      throw new Error('File exchange failed.')
    } finally {
      if (!watching.size) stop()
      else rest()
    }
  })
  tail = run.then(() => {}, () => {})
  return run
}
