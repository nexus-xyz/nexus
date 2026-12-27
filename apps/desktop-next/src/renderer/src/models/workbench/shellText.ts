// What a session's shells printed, for a feature that must not load the terminal to ask. The terminal gives the reader
// when it loads; before that no shell was drawn, and there is nothing to read.

type Reader = (session: string) => string
let reader: Reader = () => ''

export const readShellsWith = (read: Reader) => void (reader = read)
export const textOnShells: Reader = (session) => reader(session)
