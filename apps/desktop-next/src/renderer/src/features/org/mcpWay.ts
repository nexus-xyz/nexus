/** Where Nexus can be downloaded, as other pages offer it. Kept here: the local banner exports it only from its words file, outside its index. */
export const DOWNLOAD = 'https://nexus.inc/download'

export interface CustomMcpWay {
  label: string
  hint: string
  /** The desktop app has the person's MCP servers page; a browser does not. */
  opensSettings: boolean
  download?: string
}

/** The way out at the foot of Connectors: to the app's servers page, or to the desktop app. */
export function customMcpWay(desktop: boolean): CustomMcpWay {
  if (desktop) return { label: 'Custom MCP server', hint: 'Add your own server in Settings.', opensSettings: true }
  return { label: 'Custom MCP server', hint: 'MCP servers need the desktop app.', opensSettings: false, download: DOWNLOAD }
}
