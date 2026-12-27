import type { Bot } from '@shared/rest/bots'

// Run now: what a person is told when Gateway did not start the run.

export interface Refused {
  status?: number
  code?: string | null
  message: string
}

/** The title and the line of the notice. A lost answer may have started a run, so it says to look first. */
export function notRun(bot: Bot, error: Refused): [string, string] {
  const title = `${bot.name} didn't run`
  switch (error.code) {
    case 'bot_paused':
      return [title, "It's paused. Resume it, then run it."]
    case 'bot_quota':
      return [title, bot.runsPerHour === undefined ? 'It has used its runs for this hour. Try again later.' : `It has used its ${bot.runsPerHour} runs for this hour. Try again later.`]
    case 'bots_policy_off':
      return [title, bot.owner === 'company' ? "Your organization has turned this bot's runs off." : 'Your organization has turned bots off for you.']
    case 'bot_runs_off':
      return [title, "This server doesn't start bot runs yet."]
  }
  if (error.status === 404) return [title, "This bot isn't available any more."]
  if (!error.status) return [`Couldn't tell if ${bot.name} ran`, 'Look in History before you run it again.']
  return [title, error.message]
}
