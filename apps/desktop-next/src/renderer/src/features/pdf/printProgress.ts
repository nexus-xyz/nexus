import { dropAbout, notify, useNotices } from '@/models/notices'

/** Keep the same notice and focus as pages arrive. Once the dialog opens, it owns Cancel. */
export function printProgress(about: string) {
  const cancel = new AbortController()
  let preparing = true
  let long = false
  let page = 1
  let total = 0
  const action = { label: 'Cancel', run: () => { if (preparing) cancel.abort() } }
  const escape = (event: KeyboardEvent) => {
    if (event.key !== 'Escape' || event.defaultPrevented || event.isComposing) return
    event.preventDefault()
    action.run()
  }
  const update = () => {
    const description = preparing && total ? `Page ${page} of ${total}` : undefined
    useNotices.setState(items => items.map(item => item.about === about
      ? { ...item, description, action: preparing ? action : undefined }
      : item), true)
  }
  notify('Printing…', { about, stays: true })
  window.addEventListener('keydown', escape)
  const timer = setTimeout(() => { long = true; update() }, 1000)
  function end() {
    preparing = false
    clearTimeout(timer)
    window.removeEventListener('keydown', escape)
  }
  return {
    signal: cancel.signal,
    page(n: number, pages: number) {
      page = n
      total = pages
      if (long && preparing) update()
    },
    dialog() {
      end()
      if (long) update()
    },
    close() {
      end()
      dropAbout(about)
    },
  }
}
