/* global addEventListener, removeEventListener, document, location, getComputedStyle, getSelection, CSS, HTMLElement, HTMLInputElement, HTMLTextAreaElement, HTMLSelectElement, HTMLButtonElement */
/* Runs in a website, in a world of its own: the site cannot see or change it, and it has nothing of Nexus. */
;(() => {
  const selector = (element) => {
    const path = []
    while (element && element !== document.body) {
      if (element.id && document.querySelectorAll('#' + CSS.escape(element.id)).length === 1) {
        path.unshift('#' + CSS.escape(element.id))
        return path.join(' > ')
      }
      const name = element.localName
      if (!name) break
      const siblings = [...(element.parentElement?.children || [])].filter((other) => other.localName === name)
      path.unshift(CSS.escape(name) + (siblings.length > 1 ? `:nth-of-type(${siblings.indexOf(element) + 1})` : ''))
      element = element.parentElement
    }
    return 'body > ' + path.join(' > ')
  }
  const visible = (element) => element.getClientRects().length > 0 && getComputedStyle(element).visibility === 'visible' && !element.closest('[inert],[aria-hidden=true]')
  const off = (element) => element.matches(':disabled') || element.getAttribute('aria-disabled') === 'true'
  const find = (at) => {
    let element
    try {
      element = document.querySelector(at)
    } catch {
      throw Error('That is not a selector. Use one from browser_read.')
    }
    if (!(element instanceof HTMLElement)) throw Error('There is no such element. Read the page again.')
    return element
  }
  const usable = (at) => {
    const element = find(at)
    if (!visible(element)) throw Error('The element is hidden. Read the page again.')
    if (off(element)) throw Error('The element is disabled.')
    return element
  }
  const isField = (element) => element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement
  const labelOf = (element) => {
    const labels = [...(element.labels || [])]
      .map((label) => {
        const copy = label.cloneNode(true)
        copy.querySelectorAll('input,select,textarea,button').forEach((control) => control.remove())
        return copy.textContent.trim()
      })
      .join(' ')
    const named = (element.getAttribute('aria-labelledby') || '')
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent || '')
      .join(' ')
      .trim()
    return (element.getAttribute('aria-label') || named || labels || element.innerText || element.getAttribute('placeholder') || '').slice(0, 200)
  }
  const describe = (element) => ({
    type: element.getAttribute('type') || '',
    autocomplete: element.getAttribute('autocomplete') || '',
    name: element.getAttribute('name') || '',
    id: element.id || '',
    label: isField(element) ? labelOf(element) : element.getAttribute('aria-label') || '',
    placeholder: element.getAttribute('placeholder') || '',
  })
  const field = (element) => ({
    selector: selector(element),
    text: labelOf(element),
    tag: element.localName,
    type: element.type,
    disabled: off(element),
    readOnly: !!element.readOnly,
    ...(element instanceof HTMLInputElement && ['checkbox', 'radio'].includes(element.type) && { checked: element.checked }),
    /* `secret` is checked in the app: the value of a password, card or ID field goes no further. */
    ...(isField(element) && element.type !== 'file' && { value: element.type === 'password' ? '' : element.value.slice(0, 1000), field: describe(element) }),
    ...(element instanceof HTMLSelectElement && { options: [...element.options].slice(0, 100).map((option) => ({ value: option.value, text: option.text, disabled: option.disabled || option.parentElement?.disabled === true })) }),
  })
  const CHANGED = 'The page changed. Read it again.'
  const INTERACTIVE = 'a,button,input,textarea,select,summary,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[role=radio],[role=switch],[role=combobox],[role=textbox],[contenteditable=true]'

  /* The element around this one, as an event travels: through the slots and out of the shadow trees it is in. */
  const around = (element) => element.assignedSlot || element.parentElement || (element.getRootNode().host ?? null)
  const FIELD_TYPES = ['submit', 'button', 'image', 'reset']
  /* A field to fill or a box to tick, by what the browser makes of it. What the page calls it does not count. */
  const fills = (element) => (isField(element) && !FIELD_TYPES.includes(element.type)) || (element.isContentEditable && !element.matches('a,button,summary,[role=button],[role=link]'))
  /*
   * What gets the click when the agent names `element`: the nearest button, link or field around it, the field of a
   * label, or else the outermost element around it that offers itself for a click.
   */
  const pressed = (element) => {
    for (let node = element; node; node = around(node)) {
      if (node.matches(INTERACTIVE)) return node
      if (node.localName === 'label' && node.control) return node.control
    }
    let last = element
    for (let node = element; node && node !== document.body; node = around(node)) if (node.hasAttribute('onclick') || node.hasAttribute('tabindex') || getComputedStyle(node).cursor === 'pointer') last = node
    return last
  }
  /* Words that show as a picture or are only read aloud. Of a field to type in, only its own: a click there writes nothing. */
  const types = (element) => fills(element) && !['checkbox', 'radio'].includes(element.type)
  const unseen = (element) => (types(element) ? element.getAttribute('aria-label') || '' : [labelOf(element), ...[...element.querySelectorAll('img[alt],svg title,[aria-label]')].map((one) => one.getAttribute('alt') || one.getAttribute('aria-label') || one.textContent)].filter(Boolean).join(' ')).slice(0, 300)
  const textOf = (element) => (element.innerText || (element instanceof HTMLInputElement && FIELD_TYPES.includes(element.type) ? element.value : '') || '').trim().slice(0, 300)
  /* This page, and what is part of it but not of its document: open shadow trees, and frames of the same site. */
  const parts = (root) => {
    const found = [root]
    for (const element of root.querySelectorAll('*')) {
      if (element.shadowRoot) found.push(...parts(element.shadowRoot))
      else if (element.localName === 'iframe') {
        const inner = element.contentDocument
        if (inner?.body) found.push(...parts(inner))
      }
    }
    return found
  }
  /* An amount of money in any language: a number beside a currency's sign, its code or its local short form. */
  const CODES = Intl.supportedValuesOf('currency').join('|')
  const LOCAL = 'kr|zł|Kč|Ft|lei|лв|руб|р\\.|грн|сум|дин|ден|TL|Rs|Rp|RM|Fr|SFr|KM|Bs|Lek|kn|円|元|圆|圓|원|บาท|ริงกิต|درهم|ريال|ر\\.س|د\\.إ|تومان|ج\\.م|رو|টাকা|रु'
  const UNIT = `(?:\\p{Sc}|(?<![\\p{L}])(?:${CODES}|${LOCAL})(?![\\p{L}]))`
  const AMOUNT = '\\p{Nd}[\\p{Nd}.,\'’\\s]*'
  const MONEY = new RegExp(`${UNIT}\\s{0,3}${AMOUNT}|\\p{Nd}[\\-–—,.]{0,3}\\s{0,3}${UNIT}`, 'u')
  const priced = (roots) =>
    roots.some((root) => {
      const shown = root.body ? [root.body] : [...root.children].filter((one) => !['style', 'script', 'template'].includes(one.localName))
      const quiet = [...root.querySelectorAll('[itemprop=price],[aria-label],input')].map((one) => (one.matches('[itemprop=price]') ? '$' + (one.getAttribute('content') || '') : '') + ' ' + (one.getAttribute('aria-label') || '') + ' ' + (one.localName === 'input' && FIELD_TYPES.includes(one.type) ? one.value : ''))
      return [...shown.map((one) => one.innerText || ''), ...quiet].some((text) => MONEY.test(text))
    })
  /* A field for a card or an account, here or in the frame of a company that takes payments. */
  const PAYS = /stripe|adyen|braintree|paypal|klarna|checkout\.com|squareup|square-?cdn|mollie|worldpay|cybersource|authorize\.net|razorpay|mercadopago|payu|paddle|recurly|chargebee|spreedly|card-?(number|field|cvc|element)|payment/i
  const paying = (roots) =>
    roots.some(
      (root) =>
        !!root.querySelector('[autocomplete*="cc-" i]') ||
        [...root.querySelectorAll('iframe')].some((frame) => /payment/i.test(frame.allow) || PAYS.test([frame.src, frame.name, frame.title, frame.id].join(' '))),
    )

  globalThis.nexusPage = {
    read() {
      const elements = [...document.querySelectorAll(INTERACTIVE)].filter(visible)
      return { url: location.href, title: document.title, text: document.body?.innerText.slice(0, 16000) || '', elements: elements.slice(0, 200).map(field), more: Math.max(0, elements.length - 200) }
    },
    describe: (at) => describe(find(at)),
    /* What a click would do: the words of the control that gets it, its form, the text around it, and whether money is on the page. */
    control(at) {
      const element = pressed(find(at))
      const form = element.form || element.closest('form')
      const submits = !!form && ((element instanceof HTMLButtonElement && element.type === 'submit') || (element instanceof HTMLInputElement && ['submit', 'image'].includes(element.type)))
      let near = ''
      for (let node = around(element); node && node !== document.documentElement; node = around(node)) {
        near = node.innerText || ''
        if (near.length > 600) break
      }
      /* A click also reaches the buttons and links that this one is inside of. */
      const outside = []
      for (let node = around(element); node; node = around(node)) if (node.matches(INTERACTIVE)) outside.push(node)
      const totals = [...document.querySelectorAll('[class*=total i],[id*=total i],[data-testid*=total i],[aria-label*=total i]')]
        .filter(visible)
        .map((node) => (node.innerText || '').trim())
        .filter(Boolean)
        .slice(0, 6)
        .join('\n')
      const roots = parts(document)
      return {
        text: textOf(element),
        label: unseen(element),
        title: element.getAttribute('title') || '',
        outer: outside.flatMap((node) => [textOf(node), unseen(node)]).filter(Boolean).join(' ').slice(0, 600),
        submits,
        fills: fills(element) && outside.every(fills),
        near: near.slice(0, 3000),
        totals: totals.slice(0, 1000),
        page: {
          url: location.href,
          title: document.title,
          card: paying(roots),
          priced: priced(roots),
          fields: roots.flatMap((root) => [...root.querySelectorAll('input,textarea,select')]).filter((one) => !['hidden', 'submit', 'button', 'image', 'reset', 'checkbox', 'radio'].includes(one.type)).slice(0, 300).map(describe),
        },
      }
    },
    /* `expected` is what the app looked at. Another button in its place by now is not pressed. */
    click(at, expected) {
      const element = pressed(usable(at))
      if (off(element)) throw Error('The element is disabled.')
      const { text, label, title, outer, page } = this.control(at)
      if (JSON.stringify([text, label, title, outer, page.url]) !== expected) throw Error(CHANGED)
      element.scrollIntoView({ block: 'center' })
      element.focus()
      element.click()
      return 'Clicked'
    },
    type(at, text, expected) {
      const element = usable(at)
      if (JSON.stringify(describe(element)) !== expected) throw Error(CHANGED)
      if (element.isContentEditable) {
        element.focus()
        const range = document.createRange()
        range.selectNodeContents(element)
        const selection = getSelection()
        selection.removeAllRanges()
        selection.addRange(range)
        if (!document.execCommand('insertText', false, text)) {
          element.textContent = text
          element.dispatchEvent(new Event('input', { bubbles: true }))
        }
        return 'Typed'
      }
      if (!isField(element)) throw Error('Choose a text field or a list.')
      if (element.type === 'file') throw Error('Only the person can choose a file.')
      if (element.readOnly) throw Error('The field is read-only.')
      let value = text
      if (element instanceof HTMLSelectElement) {
        if (element.multiple) throw Error('Choose a list that takes one option.')
        const byText = [...element.options].filter((option) => option.text.trim() === text)
        const option = [...element.options].find((one) => one.value === text) || (byText.length === 1 ? byText[0] : null)
        if (!option || option.disabled || option.parentElement?.disabled === true) throw Error('Choose an option by its exact value or label.')
        value = option.value
      }
      const kind = element instanceof HTMLSelectElement ? HTMLSelectElement : element instanceof HTMLTextAreaElement ? HTMLTextAreaElement : HTMLInputElement
      element.focus()
      Object.getOwnPropertyDescriptor(kind.prototype, 'value').set.call(element, value)
      element.dispatchEvent(new Event('input', { bubbles: true }))
      element.dispatchEvent(new Event('change', { bubbles: true }))
      return element instanceof HTMLSelectElement ? 'Selected' : 'Typed'
    },
    /** The person points at an element. A click picks it, Escape or `unpick` gives up. */
    pick() {
      this.unpick()
      return new Promise((resolve) => {
        const box = document.createElement('div')
        box.style.cssText = 'position:fixed;z-index:2147483647;pointer-events:none;border:2px solid #0a84ff;background:rgba(10,132,255,.12);display:none'
        document.documentElement.append(box)
        const over = (event) => {
          const { left, top, width, height } = event.target.getBoundingClientRect()
          Object.assign(box.style, { display: 'block', left: left + 'px', top: top + 'px', width: width + 'px', height: height + 'px' })
        }
        // Nothing of the click reaches the page.
        const swallow = (event) => {
          event.preventDefault()
          event.stopImmediatePropagation()
        }
        const click = (event) => {
          swallow(event)
          const element = event.target
          const copy = element.cloneNode(true)
          // What the person typed into a field stays on the page.
          for (const field of [copy, ...copy.querySelectorAll('input, textarea')]) field.removeAttribute?.('value')
          for (const field of [copy, ...copy.querySelectorAll('textarea')]) if (field.localName === 'textarea') field.textContent = ''
          end({ selector: selector(element), text: (element.innerText || '').trim().slice(0, 500), html: copy.outerHTML.slice(0, 2000) })
        }
        const key = (event) => {
          if (event.key !== 'Escape') return
          swallow(event)
          end(null)
        }
        const heard = { mousemove: over, click, keydown: key, mousedown: swallow, mouseup: swallow, pointerdown: swallow, pointerup: swallow }
        const end = (picked) => {
          for (const [name, listener] of Object.entries(heard)) removeEventListener(name, listener, true)
          box.remove()
          this.stop = null
          resolve(picked)
        }
        for (const [name, listener] of Object.entries(heard)) addEventListener(name, listener, true)
        this.stop = () => end(null)
      })
    },
    unpick() {
      this.stop?.()
    },
  }
})()
