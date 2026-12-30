import { browser } from './browser'
import { consoleChecks } from './console'
import { desktop } from './desk'
import { files } from './files'
import { life } from './life'
import { nexus } from './nexus'
import { panel } from './panel'
import { recovery } from './recovery-cues'
import { rows } from './rows'
import { settings } from './settings'
import { shell } from './shell'
import { tabs } from './tab-hit'
import { needDesk, runChecks } from './lab'

// `npx tsx dev/desktop/run.ts [words of a check's name]`: what only the desktop app does, in real Electron
// (`npm run build` first) on a screen and a D-Bus of its own. Linux only.

needDesk()
const failed = await runChecks({ ...life, ...recovery, ...browser, ...consoleChecks, ...tabs, ...panel, ...desktop, ...files, ...shell, ...settings, ...nexus, ...rows }, process.argv.slice(2))
process.exit(failed ? 1 : 0)
