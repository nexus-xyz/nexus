import { createServer } from 'vite'
import { startFake } from './fake/server'

// `npm run dev:web`: the app in a normal browser, against the fake. `?world=long` opens another world.

const fake = await startFake()
process.env.VITE_NEXUS_FAKE = fake.origin
const vite = await createServer({ configFile: 'vite.web.config.ts', server: { port: Number(process.env.PORT ?? 5180), host: '127.0.0.1' } })
await vite.listen()
vite.printUrls()
console.log('  Worlds: ?world=default, empty, long, signed-out (dev/fake/worlds)\n')

const stop = () => void Promise.all([vite.close(), fake.close()]).then(() => process.exit(0))
process.on('SIGINT', stop).on('SIGTERM', stop)
