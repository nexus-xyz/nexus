// The page draws the title bar, and the system draws the window's own buttons in it. The zoom makes the bar larger or
// smaller, but not the system's buttons: these say where both meet, in the window's points and in the page's own pixels.

/** The bar's height at 100%, in the page's pixels (`h-9` in app/Shell.tsx). */
const BAR = 36
/** A Mac's traffic lights: from the window's edge to their first one, and their height. */
const LIGHTS = { x: 16, height: 14 }
/** From the window's edge to where the page's first button may start. */
const LIGHTS_END = 78
/** The page's own air before its first button (`left-3`), which the zoom changes. */
const AIR = 12

/** The bar's height in the window's points. */
export const barHeight = (zoom: number) => Math.round(BAR * zoom)
/** Where a Mac puts the lights: in the middle of the bar. */
export const lightsAt = (zoom: number) => ({ x: LIGHTS.x, y: Math.max(0, Math.round((BAR * zoom - LIGHTS.height) / 2)) })
/** The room that the page leaves for the lights, in its own pixels. */
export const lightsRoom = (zoom: number) => LIGHTS_END / zoom - AIR
