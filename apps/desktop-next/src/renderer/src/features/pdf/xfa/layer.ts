import { XfaLayer } from 'pdfjs-dist'
import { webLink } from './messages'

export interface Page {
  name: string
  attributes?: Record<string, unknown>
  children?: Page[]
  value?: string
}

// Strip external images before pdf.js creates any elements, even in a detached tree.
function localImages(page: Page) {
  const pending = [page]
  while (pending.length) {
    const node = pending.pop()!
    if (node.attributes) {
      for (const key of Object.keys(node.attributes)) {
        if (/^(on|srcset$|ping$|target$|download$|formaction$)/i.test(key)) delete node.attributes[key]
      }
    }
    if (!node.children) continue
    node.children = node.children.filter((child) => {
      if (!child) return false
      if (child.name === 'img' && !/^(blob:|data:image\/)/i.test(String(child.attributes?.src))) return false
      pending.push(child)
      return true
    })
  }
}

export function renderPage(page: Page, div: HTMLDivElement, link: (url: string) => void) {
  localImages(page)
  const viewport = XfaLayer.getPageViewport(page, {}).clone({ dontFlip: true })
  const linkService = {
    addLinkAttributes(anchor: HTMLAnchorElement, url: unknown) {
      if (!webLink(url)) return
      anchor.href = '#'
      anchor.addEventListener('click', (event) => {
        event.preventDefault()
        link(url)
      })
    },
  }
  XfaLayer.render({ div, viewport, xfaHtml: page, linkService } as Parameters<typeof XfaLayer.render>[0])
}
