import { lazy } from 'react'

export { ArtBehind } from './ArtBehind'
export { BackgroundButton } from './BackgroundButton'
export { type Choice as BackgroundChoice, choose as chooseBackground, chooseDefault as restoreBackground, useChoice as useBackground, wearThemeBackground } from './choice'
export { dots } from './draw'
export { useReduced } from './motion'
export type { PixelSceneBackground } from './pixel/scene'
/** A theme's scene, drawn by this app's shader; loaded when it is first drawn. */
export const PixelScene = lazy(() => import('./pixel/PixelScene').then((m) => ({ default: m.PixelScene })))
