import { failed, working } from '@/models/notices'
import { knownSession, readBack, type Row } from '@/models/sessions'
import { call } from '@/services/platform'

// A session as a file, or on the clipboard. Only a press loads it.

/** The conversation as Markdown: what was said, not how the agent got there. */
export function markdownOf(title: string, rows: readonly Row[]): string {
  const parts = [`# ${title}`]
  let speaker = ''
  const say = (who: string, text: string) => {
    if (speaker !== who) parts.push(`## ${who}`)
    speaker = who
    parts.push(text)
  }
  for (const row of rows) {
    if (row.kind === 'user' && row.text) say(row.from ?? 'You', row.text)
    else if (row.kind === 'text') say('Agent', row.text)
  }
  return `${parts.join('\n\n')}\n`
}

/** `Fix the login redirect` → `fix-the-login-redirect.md`. */
export function fileName(title: string): string {
  const slug = title.normalize('NFKD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 60).replace(/^-|-$/g, '')
  return `${slug || 'nexus-session'}.md`
}

/** The whole conversation, or nothing: a part of it would pass for all. */
async function asMarkdown(session: string): Promise<string> {
  const done = setTimeout(() => (over = working('Loading the whole session…')), 400)
  let over = () => {}
  const live = await readBack(session)
  clearTimeout(done)
  over()
  if (!live) throw new Error("Its earlier messages didn't load.")
  return markdownOf(knownSession(session)?.row.title ?? 'Session', live.rows)
}
export const download = (session: string) =>
  void asMarkdown(session)
    .then((text) => call('app.saveText', { name: fileName(knownSession(session)?.row.title ?? ''), text }))
    .catch(failed("Couldn't save the session"))
export const copy = (session: string) => void asMarkdown(session).then((text) => navigator.clipboard.writeText(text)).catch(failed("Couldn't copy the session"))
