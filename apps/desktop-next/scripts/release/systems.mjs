// The systems on which this app can take the place of today's (GPUI), and what its updater wants to know of each.
//
//   node scripts/release/systems.mjs <file's name> <version>   the words that are signed with a file, for minisign -t
//
// Nothing here is from npm.
import { pathToFileURL } from 'node:url'

/**
 * By the name that a run gives a system: today's app's key for it, the end of the file's name, and the oldest macOS,
 * Windows or glibc that this app opens on. Today's app also opens on older ones, and asks for this before it takes us.
 * The Mac's is Electron's own (LSMinimumSystemVersion). Linux's is of the computer that builds: nothing in it can need
 * a newer one.
 */
export const SYSTEMS = {
  'mac-arm64': ['darwin-aarch64-dmg', 'macos-arm64.dmg', '13.0'],
  'mac-x64': ['darwin-x86_64-dmg', 'macos-x86_64.dmg', '13.0'],
  windows: ['windows-x86_64-exe', 'windows-x86_64.exe', '10.0'],
  linux: ['linux-x86_64-tarball', 'linux-x86_64.tar.xz', '2.35'],
}

/**
 * What our updater signature says beside the file's own hash. `next:<key>` is only on a file that takes the place of
 * today's app. That app wants the word for it, and refuses a file that has it as an update of its own.
 */
export function words(file, version, seconds = Math.round(Date.now() / 1000)) {
  const [key] = Object.values(SYSTEMS).find(([, end]) => file === `nexus-desktop-${version}-${end}`) ?? []
  return [`timestamp:${seconds}`, `file:${file}`, `version:${version}`, ...(key ? [`next:${key}`] : [])].join('\t')
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) process.stdout.write(words(process.argv[2], process.argv[3]))
