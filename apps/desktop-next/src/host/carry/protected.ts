import { realpathSync } from 'node:fs'
import { homedir } from 'node:os'
import { posix } from 'node:path'

const HOME = ['Documents', 'Desktop', 'Downloads', 'Library/Mobile Documents', 'Library/CloudStorage']

/**
 * Whether a Mac asks the person before a program may read in this folder. To find where links lead asks nothing: that
 * looks at names and opens no folder.
 */
export function asksFirst(folder: string, platform: string = process.platform, home = homedir()): boolean {
  if (platform !== 'darwin') return false
  let real = folder
  try {
    real = realpathSync(folder)
  } catch {
    // It is gone, or may not be looked at.
  }
  // Large and small letters are one to most disks of a Mac.
  const under = (place: string, top: string) => `${posix.normalize(place).toLowerCase()}/`.startsWith(`${top.toLowerCase()}/`)
  return [folder, real].some((place) => under(place, '/Volumes') || HOME.some((name) => under(place, posix.join(home, name))))
}
