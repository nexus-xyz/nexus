// electron-builder.yml without what needs our certificates: the builds that CI makes for the team to try. On a Mac the
// app is signed with no name ("ad hoc"), as Apple silicon starts nothing without a signature.
const { readFileSync } = require('node:fs')
const { join } = require('node:path')
const { load } = require('js-yaml')

const config = load(readFileSync(join(__dirname, 'electron-builder.yml'), 'utf8'))
const { azureSignOptions: _, ...win } = config.win
module.exports = { ...config, win, mac: { ...config.mac, identity: '-', hardenedRuntime: false, notarize: false } }
