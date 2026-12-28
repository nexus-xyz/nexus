/** The Nexus page a link opens, or undefined. Only Nexus's page viewer counts (nexus-desktop-values/src/page_links.rs). */
export function pageLink(href: string): string | undefined {
  let url: URL
  try {
    url = new URL(href)
  } catch {
    return undefined
  }
  if (!/^https?:$/.test(url.protocol) || url.username || url.password) return undefined
  const [, first, second, third, id = first === 'a' ? second : undefined, rest] = url.pathname.split('/')
  let found = first === 'app' && third === 'pages' && second && !rest ? id : first === 'a' && !third ? second : undefined
  // The CLI's link through the active organization: `/app?next=/pages/<id>`.
  if (!found && /(^|\/)app\/?$/.test(url.pathname)) found = /^\/pages\/([^/?#]+)$/.exec(url.searchParams.get('next') ?? '')?.[1]
  return found && /^pag_[\w-]+$/.test(found) ? found : undefined
}
