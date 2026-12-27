import { createServer } from 'node:http'

// A website for the Browser checks: a shop with a sign-in, a popup, a download and pages that try to get out.

const page = (title: string, body: string) => `<!doctype html><html><head><title>${title}</title></head><body style="margin:0;font:16px sans-serif">${body}</body></html>`
const PAGES: Record<string, string> = {
  '/': page(
    'Test shop',
    `<h1 style="background:#0a7a3c;color:#fff;margin:0;padding:24px">Test shop</h1>
     <button id="more" onclick="this.textContent='Pressed'; console.warn('pressed')">Press me</button>
     <a id="next" href="/next">Next page</a> <a id="tab" href="/next" target="_blank">In a tab</a>
     <label>Search <input id="q" name="q"></label>
     <select id="size"><option value="s">Small</option><option value="l">Large</option></select>
     <button id="popup" onclick="window.addEventListener('message',e=>{document.title='Got '+e.data});open('/popup','signin','width=400,height=500')">Sign in with a window</button>
     <a id="file" href="/file.zip" download>Download</a>
     <button id="leave" onclick="window.onbeforeunload=()=>'stay'">Hold</button>`,
  ),
  '/next': page('Next page', '<h1>Next</h1>'),
  '/popup': page('Pretend Bank', `<button id="done" onclick="opener.postMessage('token','*');window.close()">Allow</button>`),
  '/login': page('Sign in', `<form><label>Email <input id="email" type="email"></label><label>Password <input id="pw" type="password" value="hunter2"></label><label>Card number <input id="card" value="4000 0566"></label></form>`),
  '/laden': page('Laden', `<p>Schuhe 129,00 €</p><button id="kauf" onclick="document.title='Bestellt'"><i id="icon" style="display:inline-block;width:12px;height:12px"></i> Jetzt kaufen</button>`),
  '/checkout': page('Checkout', `<p>Total: <b id="total" class="total">$20.00</b></p><button id="pay" onclick="document.title='Paid'">Pay $20.00</button>`),
}

export async function startSite() {
  let port = 0
  const http = createServer((request, response) => {
    const { pathname } = new URL(request.url ?? '/', 'http://x')
    if (pathname === '/file.zip') return response.writeHead(200, { 'Content-Type': 'application/zip', 'Content-Disposition': 'attachment; filename="tool.zip"' }).end('zip')
    if (pathname === '/redirect') return response.writeHead(302, { Location: 'app://nexus/index.html' }).end()
    // The same server under another name: another site.
    const other = `http://127.0.0.1:${port}/next`
    if (pathname === '/away') return response.writeHead(302, { Location: other }).end()
    if (pathname === '/out') return response.writeHead(200, { 'Content-Type': 'text/html; charset=utf-8' }).end(page('Out', `<a id="same" href="${other}">Go</a> <a id="tab" href="${other}" target="_blank">In a tab</a>`))
    if (pathname === '/agent') return response.end(page('Agent', request.headers['user-agent'] ?? ''))
    const body = PAGES[pathname]
    response.writeHead(body ? 200 : 404, { 'Content-Type': 'text/html; charset=utf-8' }).end(body ?? page('Not found', 'Not found'))
  })
  await new Promise<void>((resolve) => http.listen(0, '127.0.0.1', resolve))
  port = (http.address() as { port: number }).port
  return { url: `http://localhost:${port}`, other: `127.0.0.1:${port}`, close: () => (http.closeAllConnections(), http.close()) }
}
