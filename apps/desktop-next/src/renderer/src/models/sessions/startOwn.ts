import { ask } from '../change'
import { readAgain } from '../ownAgents'
import { samePerson } from '../scope'
import { listed } from './create'

/** Starts a session on one of them. Answers its id. */
export async function startOwnAgent(agent: string, project: string, text: string, made: (session: string) => void): Promise<string> {
  const same = samePerson()
  const { session } = await ask('local', 'startCustomAgent', { agent, project, text }).catch((error: Error & { code?: string }) => {
    if (error.code !== 'custom_agent_not_found') throw error
    void readAgain()
    error.message = 'This agent was removed. Pick another one next to the message box.'
    throw error
  })
  await listed(session, () => same() && made(session), 'local')
  return session
}
