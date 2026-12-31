import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

// An agent's change that brings a background: a pixel scene behind the app while it shows, worn as the person's own
// theme when they keep it.

const worn = vi.hoisted(() => vi.fn(async () => {}))
vi.mock('@/features/appearance', async (original) => ({ ...(await original<object>()), wearProposal: worn }))
const { chosenPalette } = await import('@/features/appearance')
const { useBackground, wearThemeBackground } = await import('@/features/backgrounds')
const { useThemeBackground } = await import('@/features/backgrounds/choice')
const { discard, forget, keep, proposeWithBackground, showing } = await import('./preview')

const SCENE = { kind: 'pixel-scene', scene: `sha256:${'a1'.repeat(32)}`, mask: `sha256:${'0f'.repeat(32)}`, size: [384, 216], horizon: 0.5, sky: ['#24193f', '#f8bd92'], clouds: 1, wind: 0.5 }
const night = { dark: { main: '#101014', text: '#e6e6e6' } }
const behind = () => useThemeBackground.getState().background

beforeEach(() => vi.useFakeTimers())
afterEach(() => {
  forget()
  chosenPalette.put('current', undefined)
  worn.mockClear()
  wearThemeBackground(undefined)
  vi.useRealTimers()
})

describe('a proposed background', () => {
  it('is drawn behind the app while it shows, and goes back with the preview', async () => {
    const answer = await proposeWithBackground({ ...night, background: SCENE }, 'A field at dusk.')
    expect(answer).toMatchObject({ shown: true, refusals: [] })
    expect(showing()).toEqual(night)
    expect(behind()).toEqual(SCENE)
    expect(useBackground.getState().themeScene).toBe(true)
    discard(answer.change_id!)
    expect(behind()).toBeUndefined()
  })

  it('becomes the person’s own theme when they keep it, with the colours on screen', async () => {
    chosenPalette.put('current', { version: 1, name: 'Harbor', dark: { 'nx-bg': '#121b25', 'nx-fg': '#d5dee8' } })
    const answer = await proposeWithBackground({ background: SCENE }, 'A field at dusk.')
    expect(keep(answer.change_id!)).toBe(true)
    expect(worn).toHaveBeenCalledWith(expect.objectContaining({ scene: SCENE.scene, size: [384, 216] }), { dark: { main: '#121b25', text: '#d5dee8' } })
    // What an agent kept over the old colours is in the theme now, not kept beside it; the scene stays drawn meanwhile.
    expect(showing()).toBeUndefined()
    expect(behind()).toEqual(SCENE)
  })

  it('needs a theme under it, and is refused in words when broken', async () => {
    expect(await proposeWithBackground({ background: SCENE }, 'A field.')).toMatchObject({ shown: false, refusals: [{ code: 'no_theme' }] })
    expect(await proposeWithBackground({ ...night, background: { picture: 'not a png!' } }, 'A field.')).toMatchObject({ shown: false, refusals: [{ code: 'bad_asset', at: 'background.picture' }] })
    expect(await proposeWithBackground({ ...night, background: { picture: 'iVBORw0KGgo=', shader: 'x' } }, 'A field.')).toMatchObject({ refusals: [{ code: 'bad_background', at: 'background.shader' }] })
    expect(await proposeWithBackground({ ...night, background: { ...SCENE, wind: 2 } }, 'A field.')).toMatchObject({ refusals: [{ code: 'bad_motion', at: 'background.wind' }] })
    expect(await proposeWithBackground({ dark: { main: 'black' }, background: SCENE }, 'A field.')).toMatchObject({ refusals: [{ code: 'bad_colour' }] })
    expect(behind()).toBeUndefined()
  })
})
