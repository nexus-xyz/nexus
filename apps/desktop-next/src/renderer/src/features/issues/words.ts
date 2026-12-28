import type { Issue } from '@shared/rest/issues'

/** The first message of a session about an issue. Its first line names the branch, so the issue's name comes first. */
export const promptFor = ({ id, title, url }: Issue) => `${id}: ${title}\n\n${url ? `${url}\n\n` : ''}Read this Linear issue. Find where the change belongs and propose a short plan before you edit.`

export interface Missing {
  title: string
  description: string
  /** Where it is put right. Absent: nobody in the app can. */
  fix?: { label: string; section: string }
}

/** What is missing, by the code of the refusal. Undefined: nothing is, the read failed. */
export function missing(code: string | undefined, admin: boolean): Missing | undefined {
  if (code === 'connection_required') return { title: 'Connect Linear to see your issues', description: 'Then start a session from any issue assigned to you.', fix: { label: 'Connect Linear', section: 'connections' } }
  if (code === 'connection_expired') return { title: 'Reconnect Linear to see your issues', description: 'Linear no longer accepts your saved sign-in.', fix: { label: 'Reconnect Linear', section: 'connections' } }
  if (code === 'connector_disabled') return { title: 'Linear is turned off', description: admin ? 'Turn it on for your organization to see your issues here.' : 'Ask an admin of your organization to turn it on.', ...(admin && { fix: { label: 'Open Connectors', section: 'connections' } }) }
  if (code === 'connector_not_offered' || code === 'not_configured') return { title: "Linear isn't available here yet", description: "This Nexus server doesn't offer it." }
  return undefined
}
