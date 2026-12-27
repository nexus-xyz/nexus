// electron-builder.yml for a build that people install and that updates itself: its version, where its updates come
// from, and how it is signed. The release workflow says these.
//
//   NEXUS_BUILD_VERSION   the version, also of the feed
//   NEXUS_SIGNING         `nexus`: our certificates. `trial`: a made-up one, from the keychain (CSC_NAME) or a file
//                         (WIN_CSC_LINK). `none`: no name, and then no updates either
//   NEXUS_FEED            only for a trial. A release has the one address below
//   NEXUS_PUBLISHER       Windows: the name in the certificate. Without it a build for Windows has no updates
const { readFileSync } = require('node:fs')
const { join } = require('node:path')
const { load } = require('js-yaml')

/** A folder of its own beside today's app (`desktop/` and `desktop-oss/`), which reads another file and another folder. */
const FEED = 'https://downloads.nexus.inc/desktop-next'
const CHANNELS = ['beta']

const { NEXUS_BUILD_VERSION: version, NEXUS_SIGNING: signing, NEXUS_PUBLISHER: publisher, CSC_NAME: name } = process.env
if (!/^\d+\.\d+\.\d+(-beta\.\d+)?$/.test(version ?? '')) throw new Error(`NEXUS_BUILD_VERSION is no version: ${version}`)
if (!['nexus', 'trial', 'none'].includes(signing)) throw new Error('NEXUS_SIGNING is nexus, trial or none')
const trial = signing === 'trial'
if (trial && !/^http:\/\/127\.0\.0\.1:\d+$/.test(process.env.NEXUS_FEED ?? '')) throw new Error('A trial takes its updates from this computer: NEXUS_FEED')

/** Today's app. A release with this id is installed over it. One with another id, as now, is beside it. */
const TODAYS = 'xyz.nexus.desktop'

const config = load(readFileSync(join(__dirname, 'electron-builder.yml'), 'utf8'))
const { azureSignOptions, ...win } = config.win
const updates = signing === 'none' ? {} : { nexusUpdates: { feed: trial ? process.env.NEXUS_FEED : FEED, channels: CHANNELS, ...(publisher && { publisher }), ...(signing === 'nexus' && config.appId === TODAYS && { replaces: TODAYS }) } }
module.exports = {
  ...config,
  // Nobody downloads a trial.
  ...(trial && { compression: 'store' }),
  extraMetadata: { version, ...updates },
  win: signing === 'nexus' ? { ...win, azureSignOptions: { ...azureSignOptions, publisherName: publisher } } : { ...win, ...(trial && { signtoolOptions: { signingHashAlgorithms: ['sha256'], publisherName: publisher } }) },
  // The hardened runtime loads only what one Apple team signed, so without a team the app would not open.
  mac: signing === 'nexus' ? { ...config.mac, forceCodeSigning: true } : { ...config.mac, identity: trial ? name : '-', hardenedRuntime: false, notarize: false },
  dmg: { ...config.dmg, sign: signing === 'nexus' },
}
