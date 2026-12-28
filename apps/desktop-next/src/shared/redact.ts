/** One line with what could name a person's thing taken out: quoted words, addresses, paths, mails and long tokens. */
export function redact(text: string): string {
  return (text.split('\n')[0] ?? '')
    .replace(/(["'`]).*?\1/g, '[quoted]')
    .replace(/\b[a-z][\w+.-]*:\/\/\S+/gi, '[url]')
    .replace(/[\w.+-]+@[\w-]+\.[\w.]+/g, '[email]')
    .replace(/(?:[A-Za-z]:)?(?:[\\/][^\\/\s:]+){2,}/g, '[path]')
    .replace(/\b[\w-]{24,}\b/g, '[token]')
    .slice(0, 200)
}
