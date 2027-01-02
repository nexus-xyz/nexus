import { useEffect } from 'react'
import type { Project } from '@shared/nexus-kit/protocol/types'
import { scopedStore } from '../scope'

// Where the person works: a session's folder, or a project's own folder before its first session. Views of files and
// terminals take either by one id; `project:` marks the second.

const MARK = 'project:'
export const placeOfProject = (project: string) => MARK + project
export const isProjectPlace = (place: string) => place.startsWith(MARK)
/** The cursor of a next page that cannot be asked for: a project's list of files says only that there are more. */
export const CUT = 'cut'
export const projectOfPlace = (place: string) => place.slice(MARK.length)

/** The session of the bot whose page is open: the side pane and the terminals look into it. `bot` says whose it is, so a
 *  page that goes does not leave its session to the next one. */
export const useBotPlace = scopedStore<{ bot?: string; session?: string }>(() => ({}))
/** A bot's page says which of its sessions its tools look into. Undefined: none that this app can reach. */
export function useSaysBotSession(bot: string, session: string | undefined) {
  useEffect(() => {
    useBotPlace.setState({ bot, session })
    return () => useBotPlace.setState((now) => (now.bot === bot ? { bot: undefined, session: undefined } : now))
  }, [bot, session])
}
/** The session that the open bot's page looks into. */
export const botPlaceOf = (bot: string | undefined, { bot: says, session }: { bot?: string; session?: string }) => (bot !== undefined && says === bot ? session : undefined)

/** The project of this computer that New session starts in, while that page is open. */
export const useHomeProject = scopedStore<{ project?: Project }>(() => ({}))
/** New session says which project it starts in. Only a folder of this computer can be looked into. */
export function useSaysProject(project: (Project & { server: string }) | undefined) {
  const here = project?.server === 'local' ? project : undefined
  useEffect(() => {
    useHomeProject.setState({ project: here })
    return () => useHomeProject.setState({ project: undefined })
  }, [here])
}
