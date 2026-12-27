// Where the pilot organization's Board is in a released app (crates/nexus-desktop-services/src/config/board.rs). The
// address and a hash of the organization's id come from the environment of the build, never from the repository.

export interface Pilot {
  version: string
  origin: string
  orgSha256: string
}

/** The one Gateway the pilot is for. */
const PRODUCTION = 'https://api.nexus.inc'

const sha256 = async (text: string) => [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))].map((byte) => byte.toString(16).padStart(2, '0')).join('')

/** Nothing: not a beta, not the pilot organization, not production, or an address the token must not go to. */
export async function pilotBoard({ version, origin, orgSha256 }: Pilot, gateway: string, org: string): Promise<string | undefined> {
  if (!/^\d+\.\d+\.\d+-beta\.\d+(\+.*)?$/.test(version) || gateway.replace(/\/+$/, '') !== PRODUCTION || !org) return undefined
  let url: URL
  try {
    url = new URL(origin)
  } catch {
    return undefined
  }
  if (url.protocol !== 'https:' || url.port || !url.hostname.endsWith('.prod.factory.nexus.xyz') || url.origin !== origin) return undefined
  return (await sha256(org)) === orgSha256.toLowerCase() ? `${origin}/w/${org}` : undefined
}
