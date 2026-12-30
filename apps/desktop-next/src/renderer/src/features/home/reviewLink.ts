/** A link copied from a tab or comment still names the request, not the view. */
export function reviewLink(link: string) {
  const found = /^(https?:\/\/[^\s?#]+?\/(pull|-\/merge_requests)\/(\d+))(?:[/?#]\S*)?$/.exec(link.trim())
  if (!found) return
  return { url: found[1]!, number: `${found[2] === 'pull' ? '#' : '!'}${found[3]}` }
}

/** `#12` for a GitHub pull request, `!12` for a GitLab merge request. */
export function reviewNumber(link: string): string | undefined {
  return reviewLink(link)?.number
}
