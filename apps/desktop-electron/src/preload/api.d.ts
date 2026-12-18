export interface NexusBridge {
  call<T = unknown>(method: string, params?: unknown): Promise<T>
  on(event: string, fn: (payload: any) => void): () => void
  onConnected(fn: () => void): () => void
  onMenu(fn: (channel: string) => void): () => void
  pickFolder(): Promise<string | null>
  openExternal(url: string): Promise<void>
  showInFolder(path: string): Promise<void>
  newWindow(): Promise<void>
  setTheme(theme: 'system' | 'light' | 'dark'): void
  platform: string
}

declare global {
  interface Window {
    nexus: NexusBridge
  }
}
