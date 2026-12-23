# Browser runs

These scripts use the built web app as a person does, in a real browser. A fake Gateway answers it. No sign-in, network
or graphics card is needed. They are run by hand; CI does not run them.

## Run

Build the bundle first (`apps/web/scripts/build.sh`). Run `npm ci` in the repository's root. Install Playwright and its Chromium outside the repository:

```sh
npm install --prefix ~/qa playwright && npx --prefix ~/qa playwright install chromium
export QA_NODE_MODULES=~/qa/node_modules
node apps/web/qa/run.mjs apps/web/dist --out /tmp/qa
node apps/web/qa/measure.mjs apps/web/dist --out /tmp/measures.json
```

`QA_CHROMIUM` names another Chromium to run.

| Option of `run.mjs` | What it does |
| --- | --- |
| `--only "two tabs,paste"` | Runs only the cases whose name has one of the texts. |
| `--browser firefox` | Runs in Firefox, or in `webkit`. See below. |
| `--gpu webgl2` | Draws with WebGL2 in place of WebGPU. |
| `--jobs 4` | Runs this many cases at once (2 by default). |

`run.mjs` prints `pass`, `fail` or `missing` for each case, and saves screenshots and `results.json` in `--out`.
`missing` means that the app does not offer the feature yet. The exit code is 1 when a case fails.

`measure.mjs` measures the download size, first frame, idle work, typing, streaming, scrolling and memory. Run it alone:
the software graphics card shares the processor. Compare two bundles in one sitting.

## Other browsers

```sh
PLAYWRIGHT_SKIP_BROWSER_GC=1 npx --prefix ~/qa playwright install firefox webkit
xvfb-run -a -s "-screen 0 1700x1100x24" node apps/web/qa/run.mjs apps/web/dist --browser firefox
node apps/web/qa/run.mjs apps/web/dist --browser webkit
```

The variable keeps the browsers of other Playwright versions, which `playwright install` deletes otherwise.

- **Firefox** has no graphics without a display on Linux, so it needs `xvfb-run`.
- **WebKit** is not Safari. It is WebKit's Linux build: Mesa draws, with WebGL2 only, and Ctrl is its shortcut key. It
  also shows some canvases one frame late, in any page. `browser.mjs` works around that. Check Safari on a Mac or an
  iPhone.
- Cases that need Chromium's DevTools are skipped in both.

## Files

| File | What it is |
| --- | --- |
| `cases/` | The cases, one file per area. |
| `browser.mjs` | Starts a browser with a software graphics card, and drives the app with real mouse, keys and touch. |
| `gateway.mjs` | Serves the bundle and the fake Gateway from one address: the page, the sign-in and a new chat. |
| `board.mjs` | A Board in memory, for Channels. The fake Gateway serves it once a case calls `serveBoard`. It also runs alone, for Nexus Desktop. |
| `assistant.mjs` | The Assistant in memory. The fake Gateway serves it once a case calls `serveAssistant`. |
| `core.mjs` | The fake Gateway's core protocol, on `packages/kit/src/protocol/fake-server.ts`. It answers messages, and it can refuse, stall and break the connection. |
| `code-session.mjs` | The Code session that the cases of `7-code.mjs` open. |
| `run.mjs`, `measure.mjs` | The two commands. |

## Add a case

A case is a named function in a file under `cases/`. It gets `t`: `t.open(address)` opens the app, `t.gateway` holds the
chats and the faults (`t.gateway.core.fail` refuses a call), `t.check(true or false, what should hold)` records an answer, and `t.shot(name)` keeps a picture.
The app draws on a canvas, so read its text from the accessibility copy (`app.text()`), not from the page.
