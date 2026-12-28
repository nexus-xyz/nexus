// First: it takes Stripe's marks out of the address before anything asks for it.
import './services/stripeMarks'
import { loadPageAgain, reloadWhenOld } from './services/newBuild'

// The one file the website's document names (docs/WEB.md, "The build"). It keeps its name in every build, and is small:
// it loads the app, whose files have a hash in theirs, and takes the website's first picture away once ours is there.

reloadWhenOld()
// Safari has neither.
window.requestIdleCallback ??= (run) => window.setTimeout(run, 200, { didTimeout: false, timeRemaining: () => 10 })
window.cancelIdleCallback ??= (id) => clearTimeout(id)
const cover = document.getElementById('nexus-shell')
const root = document.body.appendChild(Object.assign(document.createElement('div'), { id: 'root' }))
new MutationObserver((_, seen) => {
  if (!root.hasChildNodes()) return
  seen.disconnect()
  requestAnimationFrame(() => cover?.remove())
}).observe(root, { childList: true })

// One after the other: the app reads the website's part as it starts, and a bundler keeps no order between two imports.
import('./services/siteParts').then(() => import('./main')).catch((error: unknown) => {
  console.error(error)
  cover?.remove()
  const again = Object.assign(document.createElement('button'), { textContent: 'Reload', onclick: () => void loadPageAgain().then((goes) => goes || location.reload()) })
  again.style.cssText = 'display: block; margin-top: 16px; font: inherit'
  root.append("Couldn't load Nexus. Check your connection.", again)
  root.setAttribute('role', 'alert')
  root.style.cssText = 'padding: 64px 32px; color: CanvasText; font: 14px system-ui'
})
