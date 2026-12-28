/// <reference types="vite/client" />

declare const __APP_VERSION__: string

interface ImportMetaEnv {
  readonly VITE_NEXUS_FAKE?: string
  readonly VITE_NEXUS_GATEWAY?: string
  readonly VITE_NEXUS_CLIENT?: string
}
