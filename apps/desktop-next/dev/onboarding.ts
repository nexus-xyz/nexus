import { join } from 'node:path'
import { startFake } from './fake/server'
import { launchOnboarding } from './launch'
import { startSite } from './site/server'

const personal = process.argv.includes('--personal')
const world = personal ? 'onboarding-personal' : 'onboarding'
if (process.argv.includes('--web')) {
  const { build } = await import('vite')
  await build({ configFile: 'vite.site.config.ts', logLevel: 'error' })
  const fake = await startFake()
  const site = await startSite({ fake, files: join(import.meta.dirname, '../out/site'), world, onboarding: true })
  console.log(`Open ${site.origin}/app/sign-in?redirect_url=/app/${personal ? 'sam' : 'acme'} to start or start over.`)
  const stop = () => void Promise.all([site.close(), fake.close()]).then(() => process.exit(0))
  process.on('SIGINT', stop).on('SIGTERM', stop)
} else {
  const { build } = await import('electron-vite')
  await build({ logLevel: 'error' })
  for (;;) {
    const fake = await startFake()
    const desktop = await launchOnboarding(fake, world)
    console.log('Press Enter in this terminal to start over.')
    const again = await new Promise<boolean>((resolve) => {
      const restart = () => resolve(true)
      process.stdin.once('data', restart)
      desktop.app.once('close', () => {
        process.stdin.off('data', restart)
        resolve(false)
      })
    })
    await desktop.close()
    await fake.close()
    if (!again) break
  }
  process.stdin.pause()
}
