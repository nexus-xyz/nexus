// The app can be taken off an organization on the website while its page is open (docs/WEB.md, "The way back"). Whoever
// holds words or files that are not sent writes them down here first. The installed app never leaves this way.

/** What could not be written down. */
export interface Unkept {
  /** The file's name, or what the words are. */
  name: string
  text?: string
  file?: Blob
}

const parts: (() => Promise<Unkept[]>)[] = []
/** `write` begins at once with what needs no waiting, and answers what stays behind. */
export const beforeLeaving = (write: () => Promise<Unkept[]>) => void parts.push(write)

let leaving = false
/** Then nothing asks the person whether they want to leave. */
export const isLeaving = () => leaving

/** Has every part write now. */
export async function writeDown(): Promise<Unkept[]> {
  leaving = true
  // A part that breaks has said nothing about its words: the person hears that too.
  const left = parts.map((write) => write().catch((): Unkept[] => [{ name: 'Some unsent words or files' }]))
  return (await Promise.all(left)).flat()
}
/** The page stays after all. */
export const stays = () => void (leaving = false)
