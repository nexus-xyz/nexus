import { START } from '../data'
import type { World } from '../world'
import share from './share'

// An organization that shares outside: pages and sessions of several people, one of them reported, and somebody who asks.

const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()
const later = (days: number) => new Date(Date.now() + days * 86_400_000).toISOString()
const page = (id: string, title: string, hours: number, name: string, kind: 'public' | 'external', extra: object = {}) => ({ id, kind: 'page', pageId: `pag_${id}`, pageFormat: 'html', title, author: { name, email: `${name.split(' ')[0]!.toLowerCase()}@example.com` }, variant: 'member', mine: false, external: false, status: 'active', audience: { kind }, createdAt: at(hours), viewerUrl: `https://nexus.example/a/${id}`, ...extra })
const reader = (email: string, status: string, opens: number, extra: object = {}) => ({ email, status, opens, ...extra })

export default {
  ...share,
  rest: {
    ...share.rest,
    sharedByMe: [
      page('art_3', 'Spend dashboard', 8, 'Sam Example', 'public', { mine: true, publicUrl: 'https://nexus.example/a/tok', pageRole: 'view', opens: 31, reports: 1, expiresAt: later(20) }),
      page('art_4', 'Spend dashboard', 12, 'Sam Example', 'external', { mine: true, pageId: 'pag_art_3', pageRole: 'view', audience: { kind: 'external', people: ['kim@partner.example', 'lee@partner.example'] }, people: [reader('kim@partner.example', 'granted', 4, { lastOpenedAt: at(2) }), reader('lee@partner.example', 'granted', 0), reader('jo@partner.example', 'requested', 0, { requestedAt: at(1), message: 'Kim sent me here.' })] }),
    ],
    unlisted: [
      page('art_9', 'Press kit', 30, 'Jonas Weber', 'external', { team: 'core', audience: { kind: 'external', people: ['kim@partner.example'] }, people: [reader('kim@partner.example', 'granted', 2, { lastOpenedAt: at(20) })] }),
      page('art_10', 'Launch numbers for investors', 50, 'Ana Lima', 'public', { team: 'platform', publicUrl: 'https://nexus.example/a/tok10', opens: 208, reports: 3, includeCode: true, expiresAt: later(3) }),
      page('art_11', 'Old price list', 700, 'Ana Lima', 'public', { status: 'revoked', revokedAt: at(100), opens: 12 }),
    ],
  },
} satisfies World
