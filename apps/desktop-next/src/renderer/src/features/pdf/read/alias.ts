import { isNotesKey } from '@shared/pdfNotes'
import { call } from '@/services/platform'
import type { Identity } from './identity'

// Only arrival has finished both the index and marks when it writes this entry.
type Alias = Identity & { indexed?: number }
const ALIAS_FORMAT = 2
const alias = (sha256: string) => ({ key: 'sha-' + sha256, part: 'alias' as const, version: ALIAS_FORMAT })

export async function cachedIdentity(sha256: string): Promise<Alias | undefined> {
  try {
    const bytes = await call('app.pdf.cacheGet', alias(sha256))
    if (!bytes) return
    const { key, id, indexed } = JSON.parse(new TextDecoder().decode(bytes))
    if (typeof key !== 'string' || !isNotesKey(key)) return
    if (id !== undefined && (typeof id !== 'string' || !/^(?:[0-9a-f]{2}){8,550}$/.test(id) || /^(..)\1*$/.test(id))) return
    if (indexed !== undefined && !Number.isSafeInteger(indexed)) return
    return { key, id, indexed }
  } catch { /* Rebuild a missing or unreadable entry. */ }
}

export async function saveIdentity(sha256: string, identity: Alias) {
  await call('app.pdf.cachePut', { ...alias(sha256), bytes: new TextEncoder().encode(JSON.stringify(identity)) })
}
