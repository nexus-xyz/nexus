/** Only the desktop build reads the environment. */
export function videoEnabled(value: string | undefined) {
  return value === '1'
}

declare const __NEXUS_DESKTOP_VIDEO__: boolean
export const VIDEO = typeof __NEXUS_DESKTOP_VIDEO__ !== 'undefined' && __NEXUS_DESKTOP_VIDEO__
