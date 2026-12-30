import { isPhone, onPhone } from '@/models/settings'

// A phone's keyboard lies over the page: Safari keeps the page as tall as it was, and moves it up under its own bar.
// The page is held to the part that is seen (tokens.css, `data-phone`), so what stands at the foot stands on the keyboard.

/** Less of the page than this is a bar of the browser that comes and goes, and no keyboard. */
const KEYBOARD = 120

export function followKeyboard(): void {
  const view = window.visualViewport
  if (!view) return
  const root = document.documentElement
  /** The most that was seen at this width: with the phone turned it is another one. */
  let most = { width: 0, height: 0 }
  const fit = () => {
    // Zoomed in with two fingers it shows a part of the page, which stays as it is.
    if (!isPhone() || view.scale > 1.01) return isPhone() || delete root.dataset.phone
    if (most.width !== view.width || view.height > most.height) most = { width: view.width, height: view.height }
    root.dataset.phone = most.height - view.height > KEYBOARD ? 'keyboard' : ''
    root.style.setProperty('--seen-top', `${view.offsetTop}px`)
    root.style.setProperty('--seen-height', `${view.height}px`)
    root.style.setProperty('--seen-below', `${Math.max(0, window.innerHeight - view.offsetTop - view.height)}px`)
  }
  // The page goes under the notch and the home bar, and says itself what stays clear of them.
  const meta = document.querySelector<HTMLMetaElement>('meta[name="viewport"]')
  const start = () => {
    if (meta && isPhone() && !meta.content.includes('viewport-fit')) meta.content += ', viewport-fit=cover'
    fit()
  }
  view.addEventListener('resize', fit)
  view.addEventListener('scroll', fit)
  onPhone(start)
  start()
}
