// How the catalog is laid out before anything is searched (crates/nexus-desktop-pages/src/catalog_browse.rs `sections`).

import type { Card } from '@shared/rest/catalog'

const ROW = 6
const keyOf = (c: Card) => `${c.handle}/${c.slug}`

export function sections(picks: Card[], popular: Card[], newest: Card[]): { title: string; cards: Card[] }[] {
  const small = new Set([...picks, ...popular, ...newest].map(keyOf)).size < ROW * 2
  const shown = new Set(picks.map(keyOf))
  const fresh = (list: Card[], limit: number) => {
    const out: Card[] = []
    for (const card of list) {
      if (out.length === limit) break
      if (shown.has(keyOf(card))) continue
      shown.add(keyOf(card))
      out.push(card)
    }
    return out
  }
  return [
    { title: 'Staff picks', cards: picks },
    ...(small ? [{ title: 'Everything', cards: fresh([...popular, ...newest], Infinity) }] : [{ title: 'Most installed', cards: fresh(popular, ROW) }, { title: 'New and updated', cards: fresh(newest, ROW) }]),
  ].filter((section) => section.cards.length)
}

const short = (value: number, unit: string) => `${value >= 10 ? Math.floor(value) : String(Math.floor(value * 10) / 10)}${unit}`

export function installs(count: number): string {
  const number = count < 1000 ? String(count) : count < 1_000_000 ? short(count / 1000, 'k') : short(count / 1_000_000, 'M')
  return `${number} ${count === 1 ? 'install' : 'installs'}`
}
