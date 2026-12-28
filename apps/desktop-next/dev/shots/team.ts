import type { Shots } from './shots'

export default {
  sidebar: {
    settings: { team: true, teamOpen: true },
    run: (page) => page.getByText('running 2 agents').waitFor(),
  },
  settings: { path: '/settings?section=appearance', settings: { team: true }, run: (page) => page.getByRole('switch', { name: 'Show team in sidebar' }).waitFor() },
} satisfies Shots
