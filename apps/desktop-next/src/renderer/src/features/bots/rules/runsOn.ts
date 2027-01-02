import type { Bot, RunsOn } from '@shared/rest/bots'

// Where a bot's turns run: Nexus's cloud, or its owner's computer. A new bot runs in the cloud until the person picks.

export const RUNS_ON_DEFAULT: RunsOn = 'cloud'

export const RUNS_ON_WORDS: Record<RunsOn, string> = { cloud: 'Cloud', local: 'This computer' }

interface Where {
  owner: Bot['owner']
  /** This app has an engine on this computer to run the turns. */
  desktop: boolean
  /** The server runs local bots' conversations (`features.localBotConversation`). */
  served: boolean
}

/** The places a bot may run. A company's bot is nobody's computer. */
export const placesFor = ({ owner, desktop, served }: Where): readonly RunsOn[] => (owner === 'person' && desktop && served ? ['cloud', 'local'] : ['cloud'])

/** What a new bot is made with: the person's pick while it is offered, else the default. */
export const runsOnFor = (picked: RunsOn | undefined, places: readonly RunsOn[]): RunsOn => (picked && places.includes(picked) ? picked : RUNS_ON_DEFAULT)
