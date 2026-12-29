// electron-builder.yml for a build that people install and that updates itself: its version, its place, where its
// updates come from, and how it is signed. A release says these, and the scripts that try them.
//
//   NEXUS_BUILD_VERSION   the version, also of the feed. `x.y.z-beta.n` is for the beta channel, `x.y.z` for stable
//   NEXUS_PLACE           `beside`: an app of its own beside today's (GPUI), for the team. `installed`: it has the names of
//                         today's app and is installed over it, so that app's own updater can bring it
//                         (docs/ARCHITECTURE.md, "Taking the older app's place")
//   NEXUS_SIGNING         `nexus`: our certificates. `trial`: a made-up one, from the keychain (CSC_NAME) or a file
//                         (WIN_CSC_LINK). `later`: a release whose files are signed after the packing, by a job that
//                         runs none of this. `none`: no name, and then no updates either
//   NEXUS_FEED            only for a trial, instead of the addresses below: the one feed it has
//   NEXUS_DOWNLOADS       only for a trial, instead of NEXUS_FEED: what stands for the downloads server, with its folders
//   NEXUS_UPDATER_KEYS    only for a trial, instead of the keys below: public keys, with spaces between
//   NEXUS_PUBLISHER       Windows: the name in the certificate, once there is one
const { readFileSync } = require('node:fs')
const { join } = require('node:path')
const { load } = require('js-yaml')

/**
 * Where a channel's `latest*.yml` are. The downloads server serves a version's folder and a few names, and no others,
 * so for now a feed lives in the folder of a version that no app ever had: 0.0.0. The versions are in the folders
 * beside it, as today's app's are. docs/RELEASE.md says how the feed gets a folder with a proper name.
 */
const TRIAL = process.env.NEXUS_SIGNING === 'trial'
const DOWNLOADS = (TRIAL && process.env.NEXUS_DOWNLOADS) || 'https://downloads.nexus.inc'
const FEEDS = {
  beside: { beta: `${DOWNLOADS}/desktop-oss/beta/0.0.0-beta.1` },
  installed: { beta: `${DOWNLOADS}/desktop-oss/beta/0.0.0-beta.2`, stable: `${DOWNLOADS}/desktop/stable/0.0.0` },
}
/** Copies of today's app's own lists: the same keys sign the updates of both. */
const KEYS = { beta: 'updater-keys.txt', stable: 'updater-keys-stable.txt' }
const keysOf = (channel) => readFileSync(join(__dirname, 'build', KEYS[channel]), 'utf8').split('\n').filter((line) => line.trim() && !line.startsWith('#'))

const { NEXUS_BUILD_VERSION: version, NEXUS_PLACE: place = 'beside', NEXUS_SIGNING: signing, NEXUS_PUBLISHER: publisher, CSC_NAME: name } = process.env
if (!/^\d+\.\d+\.\d+(-beta\.\d+)?$/.test(version ?? '')) throw new Error(`NEXUS_BUILD_VERSION is no version: ${version}`)
if (!['nexus', 'trial', 'later', 'none'].includes(signing)) throw new Error('NEXUS_SIGNING is nexus, trial, later or none')
if (!FEEDS[place]) throw new Error('NEXUS_PLACE is beside or installed')
const channel = version.includes('-beta.') ? 'beta' : 'stable'
const trial = TRIAL
const installed = place === 'installed'
if (trial && !/^http:\/\/127\.0\.0\.1:\d+(\/\S+)?$/.test(process.env.NEXUS_DOWNLOADS ?? process.env.NEXUS_FEED ?? '')) throw new Error('A trial takes its updates from this computer: NEXUS_FEED or NEXUS_DOWNLOADS')
const alone = trial && !process.env.NEXUS_DOWNLOADS
if (!alone && !FEEDS[place][channel]) throw new Error('The app beside today’s has only a beta channel: x.y.z-beta.n')

const madeUp = (process.env.NEXUS_UPDATER_KEYS ?? '').split(/\s+/).filter(Boolean)
/** Each build has both, as today's app does: the person chooses, and beta also reads stable (src/main/updates.ts). */
const channels = alone ? { [channel]: { feed: process.env.NEXUS_FEED, keys: madeUp } } : Object.fromEntries(Object.entries(FEEDS[place]).map(([name, feed]) => [name, { feed, keys: trial ? madeUp : keysOf(name) }]))
const updates = signing === 'none' ? {} : { channels, ...(publisher && { publisher }) }

const config = load(readFileSync(join(__dirname, 'electron-builder.yml'), 'utf8'))
const { azureSignOptions, ...win } = config.win
/** The names that today's app has on each system, and that its updater, the Dock, the menus and `nexus://` know. */
const PROGRAM = 'nexus-desktop-gpui'
const today = installed && {
  appId: 'xyz.nexus.desktop-gpui',
  productName: 'Nexus',
  artifactName: 'nexus-desktop-${version}-${os}-${arch}.${ext}',
}
module.exports = {
  ...config,
  ...today,
  // Nobody downloads a trial.
  ...(trial && { compression: 'store' }),
  extraMetadata: {
    version,
    ...((signing !== 'none' || installed) && { nexusUpdates: { ...updates, ...(installed && { replaces: 'xyz.nexus.desktop' }) } }),
    ...(installed && { nexusProgram: PROGRAM, desktopName: `${PROGRAM}.desktop` }),
  },
  win: {
    ...(signing === 'nexus' ? { ...win, azureSignOptions: { ...azureSignOptions, publisherName: publisher } } : { ...win, ...(trial && publisher && { signtoolOptions: { signingHashAlgorithms: ['sha256'], publisherName: publisher } }) }),
    ...(installed && { executableName: PROGRAM }),
  },
  // The hardened runtime loads only what one Apple team signed, so without a team the app would not open.
  mac: {
    ...(signing === 'nexus' ? { ...config.mac, forceCodeSigning: true } : { ...config.mac, identity: trial ? name : '-', hardenedRuntime: false, notarize: false }),
    // Today's app compares the whole version, with its `-beta.n`.
    ...(installed && { bundleShortVersion: version }),
  },
  linux: { ...config.linux, ...(installed && { executableName: PROGRAM }) },
  dmg: { ...config.dmg, sign: signing === 'nexus' },
}
