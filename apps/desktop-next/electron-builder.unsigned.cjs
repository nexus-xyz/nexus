// electron-builder.yml without what needs our certificates: the builds that CI makes for the team to try. On a Mac the
// app is signed with no name ("ad hoc"), as Apple silicon starts nothing without a signature.
const { readFileSync } = require('node:fs')
const { join } = require('node:path')
const { load } = require('js-yaml')
const util = require('builder-util')

// macOS itself looks into a fresh disk image and can hold it for a while: "Resource busy". The program that makes the
// image tries 5 times to let go of it, 20 seconds in all, and electron-builder has no setting for that. 10 times is about
// three minutes.
const { exec } = util
util.exec = (file, args, ...rest) => exec(file, /[\\/]dmgbuild$/.test(file) ? ['--detach-retries', '10', ...args] : args, ...rest)

const config = load(readFileSync(join(__dirname, 'electron-builder.yml'), 'utf8'))
const { azureSignOptions: _, ...win } = config.win
module.exports = { ...config, win, mac: { ...config.mac, identity: '-', hardenedRuntime: false, notarize: false } }
