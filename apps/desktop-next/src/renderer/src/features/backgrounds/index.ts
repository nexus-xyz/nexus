import { lazy } from 'react'

export { ArtBehind } from './ArtBehind'
export { BackgroundButton } from './BackgroundButton'
export { type Choice as BackgroundChoice, choose as chooseBackground, chooseDefault as restoreBackground, useChoice as useBackground, wearThemeBackground } from './choice'
export { dots } from './draw'
export { drawnBehind } from './drawn'
export { useReduced } from './motion'
export type { PixelSceneBackground } from './pixel/scene'
/** A theme's background as it will be drawn, in a box of its own; loaded when it is first shown. */
export const ScenePreview = lazy(() => import('./pixel/ScenePreview').then((m) => ({ default: m.ScenePreview })))
/** The pictures of the person's own scenes this device holds (pixel/pictures.ts), loaded when needed. */
export const loadScenePictures = () => import('./pixel/pictures').then((m) => m.scenePictures)
