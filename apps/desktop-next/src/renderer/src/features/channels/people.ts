import type { BoardDirectory, BoardInfo } from '@shared/rest/board'

/** Whether a direct message to them can start: another person of the organization, on a board that has direct messages. */
export const canMessage = (actor: string, info: BoardInfo, rooms: BoardDirectory['rooms'] | undefined) => !!rooms && actor !== info.me && info.people.some((one) => one.actor === actor)
