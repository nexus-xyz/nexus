import type { Gateway } from '@shared/gateway'
import { CloudReads } from '@shared/cloud-read/server'
import { servedTransport } from '@shared/served'

// The cloud over REST in the page itself, only on the fake. Everywhere else it runs where the token is.

let server: CloudReads | undefined
export const readsPage = (gateway: Gateway) => servedTransport(async () => (server ??= new CloudReads(() => gateway, { id: 'org_acme', name: 'Acme', handle: 'acme' })))
