/** What a shell shows, without the titles that it gives its window: cmd.exe puts the command that runs in there. Of a
 *  title that is still on its way, nothing shows either. */
// eslint-disable-next-line no-control-regex
export const withoutTitles = (output: string) => output.replace(/\x1b\][012];[^\x07\x1b]*(?:\x07|\x1b\\|\x1b?$)/g, '')
