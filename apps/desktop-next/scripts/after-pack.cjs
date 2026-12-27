// Flips Electron's fuses on the packed binary: no ELECTRON_RUN_AS_NODE, no NODE_OPTIONS, no --inspect, the app
// loads only from its asar, and the asar is checked against the hash baked in at build time.
const { flipFuses, FuseVersion, FuseV1Options } = require('@electron/fuses')
const { existsSync } = require('node:fs')
const path = require('node:path')

exports.default = async function afterPack(context) {
  const { electronPlatformName, appOutDir, packager } = context
  const name = packager.appInfo.productFilename
  // electron-builder only warns when a file is not there, and nothing ships without its notices.
  const resources = electronPlatformName === 'darwin' ? path.join(appOutDir, `${name}.app`, 'Contents', 'Resources') : path.join(appOutDir, 'resources')
  for (const file of ['NOTICE', 'THIRD_PARTY_NOTICES.txt', 'ENGINE_THIRD_PARTY_NOTICES.txt']) if (!existsSync(path.join(resources, file))) throw new Error(`${file} is not in the app. Run \`npm run build\` first.`)
  const exe =
    electronPlatformName === 'darwin'
      ? path.join(appOutDir, `${name}.app`)
      : electronPlatformName === 'win32'
        ? path.join(appOutDir, `${name}.exe`)
        : path.join(appOutDir, packager.executableName)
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
