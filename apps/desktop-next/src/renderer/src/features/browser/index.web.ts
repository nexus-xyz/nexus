// For the website: a browser inside a session is the installed app's. Here an address opens in a tab of its own.
import { call } from '@/services/platform'

export const BrowserWindow = () => null
export const useServers = (_session: string, _on: boolean): string[] => []
export async function openAddress(_session: string, address: string) {
  await call('app.openExternal', { url: address })
  return true
}
