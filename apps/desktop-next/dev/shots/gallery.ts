import type { Shots } from './shots'

const all = { path: '/gallery', run: (page) => page.getByText('Type scale').first().waitFor() } satisfies Shots[string]
export default { all: { ...all, size: [1400, 3200] } } satisfies Shots
