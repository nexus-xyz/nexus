import { navigate } from '@/models/navigation'
import { addProject } from '@/models/sessions'
import { call } from '@/services/platform'

/** Asks for a folder, adds it as a project and starts a session there. */
export async function pickProject(): Promise<string | undefined> {
  const folder = await call('app.pickFolder')
  const project = folder ? await addProject(folder) : undefined
  if (project) navigate('home', { project })
  return project
}
