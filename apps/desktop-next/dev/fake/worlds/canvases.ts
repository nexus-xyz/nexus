import { START } from '../data'
import type { World } from '../world'
import base from './default'

// A library with a design and a deck: the person's own, and a design that a colleague only lets them read.

const at = (hours: number) => new Date(START - hours * 3_600_000).toISOString()

export default {
  ...base,
  rest: {
    pages: [
      { id: 'pag_design', title: 'Welcome screens', format: 'html', latestVersion: 1, updatedAt: at(2) },
      { id: 'pag_deck', title: 'Quarter review', format: 'html', latestVersion: 1, updatedAt: at(5) },
    ],
    sharedByMe: [],
    sharedWithMe: [{ id: 'art_d', kind: 'page', pageId: 'pag_design', pageFormat: 'html', title: 'Welcome screens', author: { name: 'Ana Lima', email: 'ana@example.com' }, mine: false, external: false, status: 'active', audience: { kind: 'org' }, createdAt: at(3), pageRole: 'view' }],
  },
} satisfies World
