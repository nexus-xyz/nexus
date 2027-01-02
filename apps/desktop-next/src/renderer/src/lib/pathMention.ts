/** How a message names a file or a folder: `@path`. The agents read a path with spaces only between quotes. Apart from
 *  mentionTokens.ts, so that the box has it without the parser. */
export const pathMention = (path: string) => (/\s/.test(path) ? `@"${path}"` : `@${path}`)
