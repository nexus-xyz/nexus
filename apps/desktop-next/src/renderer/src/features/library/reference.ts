import type { LibraryRow } from '@shared/rest/library'
import { kindOf } from './items'

// An artifact referenced in a session, in GPUI's words (crates/nexus-desktop-services/src/artifact_refs.rs).

/** GPUI's words for the agent: a shared session is its "Chat" here, which no person reads as a word of the app. */
const SENT_KIND = { site: 'Site', doc: 'Doc', sheet: 'Sheet', board: 'Design', chat: 'Chat' }

/** A larger source goes as its reference only. */
export const SOURCE_BYTES = 4 * 1024 * 1024

const ownPage = (row: LibraryRow) => row.key.startsWith('page:')

/** The data file that carries the source: Markdown for a doc or a session, plain text for the rest. */
export function sourceFile(row: LibraryRow): string {
  const stem = row.title.replace(/[^\p{L}\p{N} _-]/gu, '-').trim() || 'Artifact'
  return `${stem} (${row.id}).${['doc', 'chat'].includes(kindOf(row)) ? 'md' : 'txt'}`
}

/** The lines a message ends with. `gateway` is given for a session whose agent has a terminal. */
export function referenceBlock(row: LibraryRow, gateway?: string): string {
  const word = ownPage(row) ? 'page' : row.page ? 'share' : 'chat'
  const hint = gateway
    ? `(Nexus attached each source it could read as a file: see Attached files. For one it could not attach, run \`NEXUS_GATEWAY=${gateway} nexus pages get <page> <version> --source\`, or \`NEXUS_GATEWAY=${gateway} nexus artifacts show <id>\` for a share or a chat: Nexus for desktop reads that Gateway.)`
    : '(Nexus attached each source it could read as a file. One it could not read has its link only.)'
  const line = [`- ${row.title.replace(/\s+/g, ' ').trim()}`, SENT_KIND[kindOf(row)], `${word} ${row.id}`, row.version ? `v${row.version}` : 'latest', row.link || '-'].join(' · ')
  return ['Referenced Nexus artifacts:', hint, line].join('\n')
}
