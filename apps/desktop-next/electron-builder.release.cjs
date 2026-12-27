// electron-builder.yml for a build that people install and that updates itself: its version, where its updates come
// from, and how it is signed. The release workflow says these.
//
//   NEXUS_BUILD_VERSION   the version, also of the feed
//   NEXUS_SIGNING         `nexus`: our certificates. `trial`: a made-up one, from the keychain (CSC_NAME) or a file
//                         (WIN_CSC_LINK). `later`: a release whose files are signed after the packing, by a job that
//                         runs none of this. `none`: no name, and then no updates either
//   NEXUS_FEED            only for a trial, instead of the address below
//   NEXUS_UPDATER_KEYS    only for a trial, instead of build/updater-keys.txt: public keys, with spaces between
//   NEXUS_PUBLISHER       Windows: the name in the certificate, once there is one
const { readFileSync } = require('node:fs')
const { join } = require('node:path')
const { load } = require('js-yaml')

/**
 * Where `latest*.yml` are. The downloads server serves the folders of versions and a few names, and no others, so for
 * now the feed lives in the folder of a version that no app ever had. The versions are in the folders beside it, as
 * today's app's are, and none has a number of that app. docs/RELEASE.md says how the feed gets a folder of its own name.
 */
const FEED = 'https://downloads.nexus.inc/desktop-oss/beta/0.0.0-beta.1'
/** A copy of today's app's own list: the same key signs the updates of both. */
const KEYS = readFileSync(join(__dirname, 'build', 'updater-keys.txt'), 'utf8').split('\n').filter((line) => line.trim() && !line.startsWith('#'))

const { NEXUS_BUILD_VERSION: version, NEXUS_SIGNING: signing, NEXUS_PUBLISHER: publisher, CSC_NAME: name } = process.env
if (!/^\d+\.\d+\.\d+(-beta\.\d+)?$/.test(version ?? '')) throw new Error(`NEXUS_BUILD_VERSION is no version: ${version}`)
if (!['nexus', 'trial', 'later', 'none'].includes(signing)) throw new Error('NEXUS_SIGNING is nexus, trial, later or none')
const trial = signing === 'trial'
if (!trial && signing !== 'none' && !version.includes('-beta.')) throw new Error('There is only a beta channel: x.y.z-beta.n')
if (trial && !/^http:\/\/127\.0\.0\.1:\d+(\/\S+)?$/.test(process.env.NEXUS_FEED ?? '')) throw new Error('A trial takes its updates from this computer: NEXUS_FEED')

/** Today's app. A release with this id is installed over it. One with another id, as now, is beside it. */
const TODAYS = 'xyz.nexus.desktop'

const config = load(readFileSync(join(__dirname, 'electron-builder.yml'), 'utf8'))
const { azureSignOptions, ...win } = config.win
const beta = trial ? { feed: process.env.NEXUS_FEED, keys: (process.env.NEXUS_UPDATER_KEYS ?? '').split(/\s+/).filter(Boolean) } : { feed: FEED, keys: KEYS }
const updates = signing === 'none' ? {} : { nexusUpdates: { channels: { beta }, ...(publisher && { publisher }), ...(signing === 'nexus' && config.appId === TODAYS && { replaces: TODAYS }) } }
module.exports = {
  ...config,
  // Nobody downloads a trial.
  ...(trial && { compression: 'store' }),
  extraMetadata: { version, ...updates },
  win: signing === 'nexus' ? { ...win, azureSignOptions: { ...azureSignOptions, publisherName: publisher } } : { ...win, ...(trial && publisher && { signtoolOptions: { signingHashAlgorithms: ['sha256'], publisherName: publisher } }) },
  // The hardened runtime loads only what one Apple team signed, so without a team the app would not open.
  mac: signing === 'nexus' ? { ...config.mac, forceCodeSigning: true } : { ...config.mac, identity: trial ? name : '-', hardenedRuntime: false, notarize: false },
  dmg: { ...config.dmg, sign: signing === 'nexus' },
}
