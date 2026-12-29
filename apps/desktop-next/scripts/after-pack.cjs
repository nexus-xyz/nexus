// Flips Electron's fuses on the packed binary: no ELECTRON_RUN_AS_NODE, no NODE_OPTIONS, no --inspect, the app
// loads only from its asar, and the asar is checked against the hash baked in at build time.
const { flipFuses, FuseVersion, FuseV1Options } = require('@electron/fuses')
const { execFileSync } = require('node:child_process')
const { existsSync, renameSync } = require('node:fs')
const path = require('node:path')

/** Today's app takes an update only when the program in it has the name of its own. The packager has one name for the
 * program and its bundle, so here the program gets the other one. */
function nameOfToday(app, program) {
  renameSync(path.join(app, 'Contents', 'MacOS', path.basename(app, '.app')), path.join(app, 'Contents', 'MacOS', program))
  execFileSync('/usr/libexec/PlistBuddy', ['-c', `Set :CFBundleExecutable ${program}`, path.join(app, 'Contents', 'Info.plist')])
}

exports.default = async function afterPack(context) {
  const { electronPlatformName, appOutDir, packager } = context
  const name = packager.appInfo.productFilename
  // electron-builder only warns when a file is not there, and nothing ships without its notices.
  const resources = electronPlatformName === 'darwin' ? path.join(appOutDir, `${name}.app`, 'Contents', 'Resources') : path.join(appOutDir, 'resources')
  for (const file of ['NOTICE', 'THIRD_PARTY_NOTICES.txt', 'ENGINE_THIRD_PARTY_NOTICES.txt']) if (!existsSync(path.join(resources, file))) throw new Error(`${file} is not in the app. Run \`npm run build\` first.`)
  if (electronPlatformName === 'darwin' && existsSync(path.join(__dirname, '../resources/bin/nexus-ocr')) && !existsSync(path.join(resources, 'bin/nexus-ocr'))) throw new Error('Missing packed OCR program.')
  const exe =
    electronPlatformName === 'darwin'
      ? path.join(appOutDir, `${name}.app`)
      : electronPlatformName === 'win32'
        ? path.join(appOutDir, `${name}.exe`)
        : path.join(appOutDir, packager.executableName)
  const program = packager.config.extraMetadata?.nexusProgram
  if (electronPlatformName === 'darwin' && program) nameOfToday(exe, program)
  await flipFuses(exe, {
    version: FuseVersion.V1,
    resetAdHocDarwinSignature: electronPlatformName === 'darwin' && process.arch === 'arm64',
    [FuseV1Options.RunAsNode]: false,
    [FuseV1Options.EnableCookieEncryption]: true,
    [FuseV1Options.EnableNodeOptionsEnvironmentVariable]: false,
    [FuseV1Options.EnableNodeCliInspectArguments]: false,
    [FuseV1Options.EnableEmbeddedAsarIntegrityValidation]: true,
    [FuseV1Options.OnlyLoadAppFromAsar]: true,
    [FuseV1Options.GrantFileProtocolExtraPrivileges]: false,
  })
}
