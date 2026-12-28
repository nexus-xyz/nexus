import { startFake } from '../fake/server'
import { build } from 'vite'
import { join } from 'node:path'
import { startSite } from './server'

// `npm run dev:site`: the built app on a small website of its own (docs/WEB.md). `WORLD=long` opens another world.

await build({ configFile: 'vite.site.config.ts', logLevel: 'error' })
const fake = await startFake()
const site = await startSite({ fake, files: join(import.meta.dirname, '../../out/site'), world: process.env.WORLD, port: Number(process.env.PORT ?? 5190) })
console.log(`  The website: ${site.origin}/app/acme`)
const stop = () => void Promise.all([site.close(), fake.close()]).then(() => process.exit(0))
process.on('SIGINT', stop).on('SIGTERM', stop)
