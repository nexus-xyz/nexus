/** `#12` of a GitHub pull request's link, `!12` of a GitLab merge request's; undefined for anything else. */
export function reviewNumber(link: string): string | undefined {
  const found = /^https?:\/\/[^\s]+\/(pull|-\/merge_requests)\/(\d+)\/?$/.exec(link.trim())
  return found ? `${found[1] === 'pull' ? '#' : '!'}${found[2]}` : undefined
}
