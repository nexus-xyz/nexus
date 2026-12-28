import type { EngineProblem, LocalProblem } from '@shared/contract'

/** The release named in the host's own check (src/host/local.ts `OLDEST_ENGINE`). */
const NEEDS = '0.15.3-beta.5'
export const DOWNLOAD = 'https://nexus.inc/download'

/** The one thing besides "Try again" that helps with it. */
export type Help = 'get-nexus' | 'show-folder' | undefined

const WHY: Record<EngineProblem, { words: string; help?: Help }> = {
  'not-installed': { words: `Sessions here need the Nexus app, ${NEEDS} or newer (its Settings › App › Beta). Install it, then try again.`, help: 'get-nexus' },
  'too-old': { words: `Your Nexus app is too old. Update it to ${NEEDS} or newer (its Settings › App › Beta), then try again.`, help: 'get-nexus' },
  'no-permission': { words: 'Nexus has no permission to use this folder or file:', help: 'show-folder' },
  'disk-full': { words: 'The disk is full. Free some space, then try again.' },
  'path-too-long': { words: "A folder path is too long for this system. Keep Nexus's data in a shorter place." },
  'already-running': { words: 'Another copy of Nexus is still running. Quit it, then try again.' },
  'wrong-program': { words: "A part of Nexus can't run on this computer. Install Nexus again.", help: 'get-nexus' },
  crashed: { words: 'Nexus crashed while it was starting. Try again.' },
  stopped: { words: 'Nexus stopped before it was ready. Try again.' },
  'no-answer': { words: 'Nexus took too long to start. Try again.' },
}

export function problemWords({ why, folder }: LocalProblem): { words: string; folder?: string; help: Help } {
  const { words, help } = WHY[why]
  // Without a name there is nothing to show.
  if (why === 'no-permission') return folder ? { words, folder, help } : { words: 'Nexus has no permission to run on this computer.', help: undefined }
  return { words, help }
}
