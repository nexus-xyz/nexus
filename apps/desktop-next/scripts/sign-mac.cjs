// Signs the Mac app as electron-builder does, but for the engine: agents run in it, not Chromium. It gets none of the
// page's permissions, and the one that lets an agent control other apps, as in today's app (Codex with computer use).
const { join } = require('node:path')
const { sign } = require('app-builder-lib/out/codeSign/macCodeSign')

const ENGINE = { entitlements: join(__dirname, '..', 'build', 'entitlements.mac.engine.plist') }
exports.sign = (options) => sign({ ...options, optionsForFile: (file) => ({ ...options.optionsForFile(file), ...(file.endsWith('/Contents/Resources/bin/nexus-host') && ENGINE) }) })
