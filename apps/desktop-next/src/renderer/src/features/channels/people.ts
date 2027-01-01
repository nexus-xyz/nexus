import type { BoardDirectory, BoardInfo } from '@shared/rest/board'

/** The person's id at Nexus. Undefined for one who is only on Slack, and for Nexus itself. */
export const userOf = (actor: string) => (actor.startsWith('nexus:user:') ? actor.slice('nexus:user:'.length) : undefined)

/** Whether a direct message to them can start: another person of the organization, on a board that has direct messages. */
export const canMessage = (actor: string, info: BoardInfo, rooms: BoardDirectory['rooms'] | undefined) => !!rooms && !!userOf(actor) && actor !== info.me && info.people.some((one) => one.actor === actor)
