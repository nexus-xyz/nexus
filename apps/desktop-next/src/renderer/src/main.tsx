// First: it takes the bank's secrets out of the address before anything asks for it.
import './services/stripeSecrets'
import './ui/styles.css'
import { createRoot } from 'react-dom/client'
import { App } from './app/App'
import { Broken } from './app/Broken'
import { followKeyboard } from './app/phone'
import { brokeDown, hearErrors } from './models/errors'
import { loadSettingsWith } from './models/registry'
import { startModels } from './models/start'
import { startPlatform } from './services/platform'

// All of this is one file: each further one that the first draw waits for is a trip through the main process, which is
// busy with its own start. Features register first, then the state starts, then the first draw. Nothing here waits for a server.

const features = import.meta.glob('./features/*/register.ts', { eager: true })
loadSettingsWith(() => import('./app/settingsPages'))

hearErrors()

async function start() {
  await startPlatform()
  startModels()
  followKeyboard()
  createRoot(document.getElementById('root')!, {
    onCaughtError(error, { componentStack, errorBoundary }) {
      console.error(error, componentStack)
      brokeDown(error, { fatal: errorBoundary instanceof Broken, caught: true })
    },
  }).render(<App />)
}

if (Object.keys(features).length === 0) throw new Error('No features registered.')
// Without this, a start that fails leaves an empty window.
start().catch((error: unknown) => {
  console.error(error)
  brokeDown(error, { fatal: true })
  const root = document.getElementById('root')!
  root.textContent = `Nexus couldn't start: ${error instanceof Error ? error.message : String(error)}`
  root.style.cssText = 'padding: 64px 32px; color: CanvasText; font: 14px system-ui'
})
