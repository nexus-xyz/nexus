/* Runs only inside an isolated preview. It has no Nexus IPC, credentials or app state. */
(() => {
  const logs = [];
  let picked = null;
  let picking = false;
  const add = (level, parts) => {
    logs.push({ level, text: parts.map((part) => { try { return typeof part === 'string' ? part : JSON.stringify(part); } catch { return String(part); } }).join(' ').slice(0, 4000) });
    if (logs.length > 100) logs.shift();
  };
  for (const level of ['log', 'info', 'warn', 'error']) {
    const original = console[level].bind(console);
    console[level] = (...parts) => { add(level, parts); original(...parts); };
  }
  addEventListener('error', (event) => add('error', [event.message, event.filename, event.lineno]));
  addEventListener('unhandledrejection', (event) => add('error', [String(event.reason)]));
  const selector = (element) => {
    const path = [];
    while (element && element !== document.body) {
      if (element.id && document.querySelectorAll('#' + CSS.escape(element.id)).length === 1) {
        path.unshift('#' + CSS.escape(element.id));
        return path.join(' > ');
      }
      const name = element.localName;
      if (!name) break;
      const siblings = [...(element.parentElement?.children || [])].filter((other) => other.localName === name);
      path.unshift(name + (siblings.length > 1 ? ':nth-of-type(' + (siblings.indexOf(element) + 1) + ')' : ''));
      element = element.parentElement;
    }
    return 'body > ' + path.join(' > ');
  };
  const visible = (element) => element.getClientRects().length > 0 && getComputedStyle(element).visibility === 'visible' && !element.closest('[inert],[aria-hidden=true]');
  const interactable = (element) => {
    if (!visible(element)) throw Error('The element is hidden. Read the page again.');
    if (element.matches(':disabled') || element.getAttribute('aria-disabled') === 'true') throw Error('The element is disabled.');
  };
  const field = (element) => {
    const labels = [...(element.labels || [])].map((label) => { const copy = label.cloneNode(true); copy.querySelectorAll('input,select,textarea,button').forEach((control) => control.remove()); return copy.textContent.trim(); }).join(' ');
    const named = (element.getAttribute('aria-labelledby') || '').split(/\s+/).map((id) => document.getElementById(id)?.textContent || '').join(' ').trim();
    const text = element.getAttribute('aria-label') || named || labels || element.innerText || element.getAttribute('placeholder') || '';
    return { selector: selector(element), text: text.slice(0, 200), tag: element.localName, type: element.type, disabled: element.matches(':disabled') || element.getAttribute('aria-disabled') === 'true', readOnly: !!element.readOnly,
      ...(element instanceof HTMLInputElement && ['checkbox', 'radio'].includes(element.type) ? { checked: element.checked } : {}),
      ...((element instanceof HTMLInputElement && !['password', 'file'].includes(element.type)) || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement ? { value: element.value.slice(0, 1000) } : {}),
      ...(element instanceof HTMLSelectElement ? { options: [...element.options].slice(0, 100).map((option) => ({ value: option.value, text: option.text, disabled: option.disabled || option.parentElement?.disabled === true })) } : {}) };
  };
  /* The control a click on `element` reaches: the click climbs from an icon or a word to the button or link around it,
     and a label passes it to its field. With no such control, it is the outermost element that shows itself as
     clickable, and else `element`. */
  const CONTROLS = 'button,a,input,select,textarea,summary,label,[role=button],[role=link],[role=menuitem],[role=option],[role=tab],[role=radio],[role=checkbox],[role=switch]';
  const reached = (element) => {
    const control = element.closest(CONTROLS);
    if (control instanceof HTMLLabelElement) return control.control || control;
    if (control instanceof HTMLElement) return control;
    let target = element;
    for (let node = element; node && node !== document.body && node !== document.documentElement; node = node.parentElement) {
      if (node instanceof HTMLElement && (node.onclick || node.hasAttribute('onclick') || node.localName.includes('-') || getComputedStyle(node).cursor === 'pointer')) target = node;
    }
    return target;
  };
  /* The words a control shows: its text, and the names of the pictures in it. An icon drawn as a word can touch the
     next word ("lockPay"), so such a text also comes piece by piece. */
  const spoken = (element) => {
    const text = element.innerText || '', pieces = [];
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT);
    while (walker.nextNode() && pieces.length < 50) { const piece = walker.currentNode; if (piece.data.trim() && piece.parentElement && visible(piece.parentElement)) pieces.push(piece.data.trim()); }
    const parts = [text, pieces.join(' ').replace(/\s+/g, ' ').toLowerCase() === text.trim().replace(/\s+/g, ' ').toLowerCase() ? '' : pieces.join('\n'), element.shadowRoot?.textContent || ''];
    if (element instanceof HTMLInputElement && ['submit', 'button', 'image', 'reset'].includes(element.type)) parts.push(element.value, element.alt || '');
    for (const node of element.querySelectorAll('img[alt],svg title,[aria-label],[title]')) parts.push(node.getAttribute('alt') || '', node.getAttribute('aria-label') || '', node.getAttribute('title') || '', node.localName === 'title' ? node.textContent : '');
    return parts.map((part) => part.trim()).filter(Boolean).join('\n');
  };
  /* The name a control has for a screen reader. A label counts for a button only: "Pay by card" beside a choice pays
     nothing. */
  const named = (element) => {
    const ids = (element.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean);
    return [element.getAttribute('aria-label') || '', ...ids.map((id) => document.getElementById(id)?.textContent || ''), ...(acts(element) ? [...(element.labels || [])] : []).map((label) => label.innerText || '')].map((part) => part.trim()).filter(Boolean).join('\n');
  };
  /* Whether a control acts when clicked. A link that only opens an address, and a field, do not. */
  const acts = (element) => {
    if (element instanceof HTMLInputElement) return ['submit', 'button', 'image'].includes(element.type);
    if (element instanceof HTMLSelectElement || element instanceof HTMLTextAreaElement || element.localName === 'summary') return false;
    if (['radio', 'checkbox', 'switch', 'tab', 'option'].includes(element.getAttribute('role') || '')) return false;
    if (element instanceof HTMLAnchorElement && element.getAttribute('role') !== 'button') return !/^(?!#|javascript:)./i.test((element.getAttribute('href') || '').trim());
    return true;
  };
  /* Whether the page takes a card: a card field of its own, or the frame of a payment service that shows one. */
  const asksForCard = () => !!document.querySelector('[autocomplete*=cc-]') || [...document.querySelectorAll('iframe')].some((frame) => {
    const rect = frame.getBoundingClientRect();
    return rect.width > 40 && rect.height > 10 && visible(frame) && /stripe|adyen|braintree|checkout\.com|paypal|squareup|squarecdn|worldpay|mollie|klarna|cybersource|authorize\.net|mercadopago|payment|card.?number/i.test([frame.src, frame.name, frame.title].join(' '));
  });
  const click = (event) => {
    if (!picking) return;
    event.preventDefault(); event.stopImmediatePropagation();
    const element = event.target instanceof Element ? event.target : null;
    if (element) {
      const rect = element.getBoundingClientRect();
      picked = { selector: selector(element), text: (element.textContent || '').trim().slice(0, 1000), width: Math.round(rect.width), height: Math.round(rect.height) };
    }
    picking = false; document.documentElement.style.cursor = '';
  };
  addEventListener('click', click, true);
  addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      const wasPicking = picking; picking = false; document.documentElement.style.cursor = '';
      if (!wasPicking) location.href = 'nexus-preview-key://escape';
    } else if ((event.metaKey || event.ctrlKey) && event.shiftKey && !event.altKey && !event.isComposing && !event.repeat) {
      const action = { Backslash: 'toggle', KeyB: 'browser', KeyT: 'terminal' }[event.code];
      if (action) { event.preventDefault(); location.href = 'nexus-preview-key://' + action; }
    }
  }, true);
  Object.defineProperty(window, '__nxPreview', { value: {
    info() { return { url: location.href, title: document.title, logs: [...logs], picked, picking }; },
    pick() { picking = true; picked = null; document.documentElement.style.cursor = 'crosshair'; },
    cancelPick() { picking = false; picked = null; document.documentElement.style.cursor = ''; },
    read() { const elements = [...document.querySelectorAll('a,button,input,textarea,select,[role=button],[role=checkbox],[role=radio],[role=combobox],[role=textbox],[contenteditable=true]')].filter(visible); return { url: location.href, title: document.title, text: document.body?.innerText.slice(0, 16000) || '', elements: elements.slice(0, 100).map(field) }; },
    click(selector) { const element = document.querySelector(selector); if (!(element instanceof HTMLElement)) throw Error('Element not found'); interactable(element); element.scrollIntoView({ block: 'center' }); element.focus(); element.click(); return 'Clicked'; },
    describe(selector) {
      const element = document.querySelector(selector);
      if (!(element instanceof HTMLElement)) throw Error('Element not found');
      const label = element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement ? field(element).text : (element.getAttribute('aria-label') || '');
      return { type: element.getAttribute('type') || '', autocomplete: element.getAttribute('autocomplete') || '', name: element.getAttribute('name') || '', id: element.id || '', label, placeholder: element.getAttribute('placeholder') || '' };
    },
    /* What a click on `selector` would do, for the app's purchase prompt: the words of the control that the click
       reaches, its form, the text around it (where a total shows), and whether the page asks for a card. */
    purchase(selector) {
      const element = document.querySelector(selector);
      if (!(element instanceof HTMLElement)) throw Error('Element not found');
      const target = reached(element);
      const form = target.form || target.closest('form');
      const submits = !!form && ((target instanceof HTMLButtonElement && target.type === 'submit') || (target instanceof HTMLInputElement && (target.type === 'submit' || target.type === 'image')));
      let near = '';
      for (let node = target.parentElement; node && node !== document.documentElement; node = node.parentElement) { near = node.innerText || ''; if (near.length > 600) break; }
      const totals = [...document.querySelectorAll('[class*=total i],[id*=total i],[data-testid*=total i],[aria-label*=total i]')].filter(visible).map((node) => (node.innerText || '').trim()).filter(Boolean).slice(0, 6).join('\n');
      return {
        text: spoken(target).slice(0, 600), label: named(target).slice(0, 600), title: target.getAttribute('title') || '',
        role: target.getAttribute('role') || '', tag: target.tagName.toLowerCase(), type: target.getAttribute('type') || '',
        form: form ? [form.getAttribute('action') || '', form.id, form.getAttribute('name') || '', form.getAttribute('aria-label') || ''].join(' ') : '',
        submits, button: acts(target), near: near.slice(0, 3000), totals: totals.slice(0, 1000),
        page: { url: location.href, title: document.title, lang: target.closest('[lang]')?.getAttribute('lang') || '', card: asksForCard() },
      };
    },
    type(selector, text) {
      const element = document.querySelector(selector);
      /* No agent types a password: the app hands the field to the person. */
      if (element instanceof HTMLInputElement && element.type === 'password') throw Error('Agents never type passwords. Hand the field to the person.');
      if (element instanceof HTMLElement && element.isContentEditable) {
        interactable(element); element.focus();
        const range = document.createRange(); range.selectNodeContents(element);
        const selection = getSelection(); selection.removeAllRanges(); selection.addRange(range);
        if (!document.execCommand('insertText', false, text)) { element.textContent = text; element.dispatchEvent(new Event('input', { bubbles: true })); }
        return 'Typed';
      }
      if (!(element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement || element instanceof HTMLSelectElement)) throw Error('Choose a text input or select field');
      interactable(element);
      if (element.readOnly) throw Error('The field is read-only.');
      let value = text;
      if (element instanceof HTMLSelectElement) {
        if (element.multiple) throw Error('Choose a single-selection field.');
        const byValue = [...element.options].find((option) => option.value === text);
        const byText = [...element.options].filter((option) => option.text.trim() === text);
        const option = byValue || (byText.length === 1 ? byText[0] : null);
        if (!option || option.disabled || option.parentElement?.disabled === true) throw Error('Choose an enabled option by its exact value or label.');
        value = option.value;
      }
      const proto = element instanceof HTMLSelectElement ? HTMLSelectElement.prototype : element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      element.focus();
      Object.getOwnPropertyDescriptor(proto, 'value').set.call(element, value);
      element.dispatchEvent(new Event('input', { bubbles: true })); element.dispatchEvent(new Event('change', { bubbles: true }));
      return element instanceof HTMLSelectElement ? 'Selected' : 'Typed';
    }
  }});
})();
