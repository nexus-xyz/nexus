import type { Playback } from '@/models/film/playback'

export function press(key: string, playback: Playback, duration: number, note: () => void, zoom: (factor: number) => void, reserved = false) {
  const { playing, ready, point } = playback.get()
  if (!ready || (reserved && !(key === 'Escape' && point))) return false
  const step = /^(Shift\+)?Arrow(Up|Down|Left|Right)$/.exec(key)
  if (step) playback.step((step[1] ? 10 : 1) * (step[2] === 'Down' || step[2] === 'Left' ? -1 : 1))
  else if (key === ' ' || key === 'Space') playback.play(!playing)
  else if (key === 'Home' || key === 'End') playback.step(key === 'Home' ? -duration : duration)
  else if (key === 'c' || key === 'C') note()
  else if (key === '[' || key === ']') playback.mark(key === ']')
  else if (key === 'Shift++' || key === '+') zoom(2)
  else if (key === '-') zoom(0.5)
  else if (key === 'Escape' && point) playback.point(null)
  else return false
  return true
}

interface Target {
  closest(selector: string): unknown
}

const field = 'input,textarea,select,[contenteditable],[role="menu"],[role="dialog"]'

export function pageKeys(page: { hasFocus(): boolean; activeElement: Target | null; querySelector(selector: string): unknown }) {
  return !page.querySelector('[role="dialog"], [role="menu"]') && (!page.hasFocus() || !page.activeElement?.closest(field))
}

export function editorKey(key: string, target: Target, tabbed: boolean) {
  if (target.closest(field)) return
  if ((key === ' ' || key === 'Enter') && target.closest('button')) {
    if (tabbed) return
    if (target.closest('[data-transport]')) return ' '
  }
  return key
}

export function focusStage(session: string) {
  for (const stage of document.querySelectorAll<HTMLElement>('[data-testid="video-stage"]')) {
    if (stage.dataset.session === session) stage.focus({ preventScroll: true })
  }
}
