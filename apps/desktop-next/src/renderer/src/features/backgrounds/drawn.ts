import { defaultInterface } from '@/models/interface'
import { type Art, artOf, useChoice, useThemeBackground } from './choice'

/**
 * What is drawn behind New session now, as ArtBehind.tsx draws it: the worn theme's own scene (its `background`, as it
 * came) while the person keeps it on, else the device's art, else nothing.
 */
export function drawnBehind(now = Date.now()): { scene: unknown } | { art: Art } | null {
  if (defaultInterface) return null
  const choice = useChoice.getState()
  const { background } = useThemeBackground.getState()
  if (choice.themeScene && background !== undefined) return { scene: background }
  const art = artOf(choice.pick, now)
  return art ? { art } : null
}
