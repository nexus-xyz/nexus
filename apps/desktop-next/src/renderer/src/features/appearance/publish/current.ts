import { readInterface } from '@/features/agent-window'
import { drawnBehind } from '@/features/backgrounds'
import { chosenPalette } from '../chosenPalette'
import { type Current, readBackground } from './publish'

/** The art's name, as Settings shows it. */
const named = (art: string) => art[0]!.toUpperCase() + art.slice(1)

/**
 * What is on screen now, to publish as it is: the worn theme's colours with what an agent's change the person kept put
 * over them, its layout, and whatever is drawn behind the app. Null: the window wears Nexus's own colours, which are no
 * theme to publish.
 */
export function currentTheme(now = Date.now()): Current | null {
  const { worn } = readInterface()
  if (!worn) return null
  const theme = chosenPalette.getState().current
  const drawn = drawnBehind(now)
  const background = drawn && 'scene' in drawn ? readBackground(drawn.scene) : null
  return {
    name: theme?.name ?? 'My theme',
    ...(theme?.description && { description: theme.description }),
    colours: worn,
    ...(theme?.layout !== undefined && { layout: theme.layout }),
    background,
    ...(drawn && 'art' in drawn && { art: named(drawn.art) }),
  }
}
