import { expect, it, vi } from 'vitest'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { form } from './fixture.test-helper'
import { renderPage } from './layer'

vi.mock('pdfjs-dist', () => import('pdfjs-dist/legacy/build/pdf.mjs'))

it.each([['Name', false], ['Town', true]] as const)('lays out the XFA caption %s', async (caption, rich) => {
  const task = getDocument({ data: form(caption, false, rich), enableXfa: true, verbosity: 0 })
  try {
    const pdf = await task.promise
    expect(pdf.isPureXfa).toBe(true)
    expect(JSON.stringify(await (await pdf.getPage(1)).getXfa())).toContain(caption)
  } finally {
    await task.destroy()
  }
})

it('leaves hybrid forms on their AcroForm pages', async () => {
  const task = getDocument({ data: form('Name', true), enableXfa: true, verbosity: 0 })
  try {
    const pdf = await task.promise
    expect((await pdf.getMetadata()).info).toMatchObject({ IsXFAPresent: true, IsAcroFormPresent: true })
    expect(pdf.isPureXfa).toBe(false)
  } finally {
    await task.destroy()
  }
})

it('renders rich text without handlers, script links or external images', () => {
  const created: string[] = []
  const attributes: string[] = []
  class Element {
    style = {}
    append() {}
    querySelectorAll() { return [] }
    setAttribute(name: string) { attributes.push(name) }
    set href(value: string) { attributes.push(value) }
  }
  class Anchor extends Element {}
  vi.stubGlobal('HTMLAnchorElement', Anchor)
  vi.stubGlobal('document', {
    createElement(name: string) {
      created.push(name)
      return name === 'a' ? new Anchor() : new Element()
    },
    createTextNode: (text: string) => text,
  })
  try {
    renderPage({
      name: 'div', attributes: { style: { width: '400px', height: '600px' } },
      children: [
        { name: 'p', attributes: { class: ['xfaRich'] }, children: [
          { name: 'img', attributes: { src: 'x', onerror: 'alert(1)' } },
          { name: 'a', attributes: { href: 'javascript:alert(1)', onclick: 'alert(2)' }, value: 'Click' },
          { name: 'img', attributes: { src: 'https://example.org/picture' } },
        ] },
      ],
    }, new Element() as unknown as HTMLDivElement, vi.fn())
    expect(created).toEqual(['div', 'p', 'a'])
    expect(attributes).toEqual(['class', 'class'])
  } finally {
    vi.unstubAllGlobals()
  }
})
