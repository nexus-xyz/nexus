/** The first names of a list, then how many more. */
export const namesOf = (names: readonly string[], most = 4) => (names.length <= most ? names.join(', ') : `${names.slice(0, most).join(', ')} and ${names.length - most} more`)

const SPELLED: Record<string, string> = { github: 'GitHub', gitlab: 'GitLab', hubspot: 'HubSpot' }
/** The name of a connector whose list is not at hand: `google-calendar` is Google Calendar. */
export const connectorName = (slug: string) => SPELLED[slug] ?? slug.replace(/[-_]+/g, ' ').replace(/\b[a-z]/g, (one) => one.toUpperCase())
