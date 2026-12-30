// Small originals for the reader. Build the large case only when its world is opened.
const display = (data: Record<string, string>) => ({ output_type: 'display_data', metadata: {}, data })
const stream = (text: string) => ({ output_type: 'stream', name: 'stdout', text })
const code = (execution_count: number, source: string, ...outputs: object[]) => ({ cell_type: 'code', source, metadata: {}, execution_count, outputs })
const notebook = (...cells: object[]) => JSON.stringify({ nbformat: 4, nbformat_minor: 4, metadata: { language_info: { name: 'python' } }, cells })

const plot = '<svg xmlns="http://www.w3.org/2000/svg" width="360" height="110" viewBox="0 0 360 110">' +
  '<path fill="none" stroke="gray" d="M20 8V98H350"/><path fill="none" stroke="teal" stroke-width="3" d="M20 98L100 93L180 76L260 48L340 10"/>' +
  [98, 93, 76, 48, 10].map((y, i) => '<circle fill="teal" r="4" cx="' + (20 + 80 * i) + '" cy="' + y + '"/>').join('') + '</svg>'

export const example = 'def readings(rows):\n    return [row["distance_in_metres"] for row in rows if row["elapsed_seconds"] <= 4]\n'
export const instructions = notebook({
  cell_type: 'markdown', metadata: {},
  source: '# Filter the measurements\n\nUse `readings` to keep the first four seconds.\n\n```python\n' + example + '```',
})

export const sample = notebook(
  { cell_type: 'markdown', metadata: {}, source: '# Distance over time\n\nA cart starts at rest. Compare the first four seconds.' },
  code(1, 't = np.arange(5)\ndistance = t ** 2\nprint("5 samples")', stream('\r1 sample\r\x1b[32m5 samples\x1b[0m\n')),
  code(2, 'display(rule, measurements.head(3))',
    display({ 'text/latex': '$\\displaystyle d(t) = t^{2}$', 'text/plain': 'd(t) = t²' }),
    display({ 'text/html': '<table><tr><th>Time (s)</th><th>Distance (m)</th></tr><tr><td>0</td><td>0</td></tr><tr><td>1</td><td>1</td></tr><tr><td>2</td><td>4</td></tr></table>',
      'text/plain': 'Time (s)    Distance (m)\n       0               0\n       1               1\n       2               4' })),
  code(3, 'plt.plot(t, distance, "o-")', display({ 'image/svg+xml': plot, 'text/plain': 'Distance rises from 0 to 16 metres' })),
  code(4, 'distance[5]', { output_type: 'error', ename: 'IndexError', evalue: 'Index out of range', traceback: ['\x1b[36mCell 4, line 1\x1b[0m', '\x1b[1;31mIndexError\x1b[0m: Index out of range'] }),
  code(5, 'display(notes)', display({ 'text/markdown': '**Next step**  \nCollect a sixth sample.' })),
  code(6, 'print(log)', stream(Array.from({ length: 60 }, (_, i) => 'Sample ' + (i + 1)).join('\n'))),
)

export function hostile(server = 'http://127.0.0.1:9876', bytes = 20 * 1024 * 1024) {
  const html = '<meta http-equiv="refresh" content="0;url=' + server + '/refresh"><base href="' + server + '/">' +
    '<link rel="dns-prefetch" href="//notebook-dns.example.test"><link rel="preconnect" href="' + server + '">' +
    '<link rel="stylesheet" href="' + server + '/style"><style>@import "' + server + '/css";</style>' +
    '<script>fetch("' + server + '/script");parent.postMessage({kind:"bad"},"*")</script>' +
    '<img src="' + server + '/image" onerror="location.href=\'/error\'"><iframe src="' + server + '/frame"></iframe>' +
    '<iframe srcdoc="&lt;script&gt;parent.postMessage(1,\'*\')&lt;/script&gt;"></iframe>' +
    '<iframe srcdoc="&lt;iframe src=&quot;' + server + '/nested&quot;&gt;&lt;/iframe&gt;"></iframe>' +
    '<div style="background-image:url(' + server + '/background)">Styled text</div>' +
    '<a href="' + server + '/popup" target="_blank" rel="noreferrer">New window</a>' +
    '<form action="' + server + '/form"><button autofocus>Send</button></form>' +
    '<a href="' + server + '/link" ping="' + server + '/ping" target="_top">Web link</a><a href="javascript:alert(1)">Script link</a>'
  const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="90" height="30">' +
    '<script>fetch("' + server + '/svg")</script><image href="' + server + '/pixel"/><use href="' + server + '/remote.svg#shape"/>' +
    '<foreignObject width="90" height="30"><img xmlns="http://www.w3.org/1999/xhtml" src="' + server + '/foreign"/></foreignObject>' +
    '<text y="20" fill="gray">Chart</text></svg>'
  const columns = Array.from({ length: 32 }, (_, index) => index + 1)
  const wide = '<table><tr>' + columns.map((n) => '<th>Reading ' + n + '</th>').join('') + '</tr><tr>' +
    columns.map((n) => '<td>' + (n * n).toFixed(2) + '</td>').join('') + '</tr></table>'
  return notebook(
    code(1, 'display(report)', display({ 'text/html': html + svg, 'text/plain': 'Static report' })),
    code(2, 'display(chart)', display({ 'image/svg+xml': svg })),
    code(3, 'print(message)', stream('\x1b]52;c;ZmFrZQ==\x07\x1b[2J\x1b]8;;' + server + '/escape\x1b\\No link\x1b]8;;\x1b\\')),
    code(4, 'display(growing)', display({ 'text/html': '<div>Growing</div><script>setInterval(() => document.body.append(document.createElement("p")), 10)</script>' })),
    code(5, 'display(widget)', display({ 'application/x-widget': '{}' })),
    code(6, 'print(large)', stream('Large output\n' + 'x'.repeat(bytes) + '\nEnd of large output')),
    code(7, 'display(rows)', ...Array.from({ length: 5000 }, (_, i) => display({ 'text/plain': 'Result ' + (i + 1) }))),
    code(8, 'display(tall)', display({ 'text/html': '<p>First row</p>' + '<br>'.repeat(10_000) + '<p>Last row</p>', 'text/plain': 'Tall output' })),
    code(9, 'display(slow)', display({ 'text/html': '<table>' + '<tr><td>Value</td><td>1</td></tr>'.repeat(30_000) + '</table>', 'text/plain': 'Slow table' })),
    code(10, 'display(wide)', display({ 'text/html': wide, 'text/plain': 'Wide table' })),
  )
}
