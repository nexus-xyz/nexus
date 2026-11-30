# Pages

A page is a standalone file that a person publishes to their Nexus organization.
It is HTML, Markdown, or one React component. It is private until its owner shares it.
Answer in chat by default.
Create pages or boards on request, including decks and design screens.
Length alone does not justify publication.
Offer useful pages or boards after answering in chat. Create them only after agreement.

## Publish and change

Write the workspace file before publishing.

```sh
nexus pages publish report.html             # a new page, version 1
nexus pages update <page-id> report.html    # the next version of the same page
nexus pages list
nexus pages get <page-id> --source --out report.html
nexus pages versions <page-id>
nexus pages restore <page-id> 1
```

- `publish` prints the page's id (`pag_…`) and a line `View it: <link>`. Give the person that link.
- File extensions set the format: `.md` and `.markdown` for Markdown, `.jsx` and `.tsx` for React, otherwise HTML. Override with `--format`.
- The title is `--title`, else the file's `<title>` or first `#` heading, else the file name.
- For requested changes, update the same page. Do not publish another.
- `update --base N` refuses writes when a version newer than N exists.
- Versions are immutable: at most 16 MiB each, 500 per page.
- In desktop Code sessions, read `desktop` before publishing.

## See how it renders

- `nexus pages frame <page-id>` prints a signed address valid for five minutes, without sign-in. Open it with an available browser tool.
- `nexus pages open <page-id>` opens the page in the person's browser.

## Find pages in the Library

In Nexus UI and desktop, the Library has All, My drafts, Shared with me and Shared by me.
My drafts lists only your pages. All and Shared with me include incoming shares.
Filter by Sites, Docs, Sheets, Boards or Chats. Tab counts follow the filter.
Each page appears once, even with multiple shares.
Use a row's **…** menu without opening the row.
Actions: Open, Copy link, Share…, Version history…, Download, Revoke link…, Delete….
Desktop also lists other shares.
Search narrows the selected view by title, sharer or audience.
Drafts open your page. Shares open their assigned version and access.
Another organization's share opens in the browser.

## Reference an artifact in a session

In the desktop Library, **Add to a session…** targets a new or recent session.
Or use **+** → **Add artifacts…** in a composer.
Artifacts wait as versioned chips until you send.
The message lists each title, kind, id, version and link.
Desktop reads sources with its sign-in, up to 4 MB each.
A chat gets data files. A Code agent gets files under "Attached files".
For missing files, the message names the desktop Gateway for `nexus pages get`.
Click a sent chip to open it in the Workbench.
Another organization's share cannot be added.

## Share

Share a page only when the person asks.

```sh
nexus pages share <page-id> --org                      # everyone in the organization
nexus pages share <page-id> --team web                 # or --people a@x,b@y
nexus pages share <page-id> --to ada@partner.example   # named people outside, by email
nexus pages share <page-id> --public --expires 30d     # anyone with the link
nexus pages share <page-id> --team web --pin 2         # readers see version 2, not the latest
```

- `--team` shares with that team and its subteams.
- Outside readers sign in with the named email. The person sends the link; Nexus sends no email.
- Organization settings can forbid share types. Commands explain refusals.
- Use Nexus UI for edit access, comments and remixes. The CLI cannot do these.
- `nexus pages delete <page-id> --yes` deletes the page, its versions and its shares for good. Run it only when the person asks for exactly that.

## What a page may contain

| Format | Rules |
| --- | --- |
| HTML | A full document. Scripts load only from cdnjs.cloudflare.com, cdn.jsdelivr.net/npm/, unpkg.com, cdn.tailwindcss.com and code.jquery.com. Fonts load from Google Fonts |
| React | One file with one default-exported component, `export default function App() { … }`, styled with Tailwind classes |
| Markdown | Prose. It runs no scripts |

- A page can fetch only from its own host. It cannot submit forms, open windows, navigate away or download files.
- A page cannot load images from other sites. Put images in the file as data URLs or inline SVG.
- A React page may import only `react`, `react-dom`, `recharts`, `lucide-react`, `d3`, `three`, `lodash`, `papaparse`, `mathjs` and `chart.js`.
- Gateway refuses a page with a password field, a form that submits somewhere, a meta refresh, an iframe, an object or embed tag, or `eval` of decoded text. The error says which.

## What a page can call

An HTML or React page has `window.nexus`, a bridge to the reader's own session.

- `await window.nexus.complete(prompt)` asks a model and returns the answer's text. It also takes `{ messages: [{ role, content }], maxTokens }`.
- The reader pays for each call. So call it on a user action, and show the error when it throws.
- `window.nexus.storage` keeps text by key: `get(key)`, `set(key, value)`, `delete(key)` and `list(prefix)`.
- A stored value is the reader's own. Pass `{ shared: true }` last for one copy that every reader sees.
- A page opened from a public link has no bridge. A Markdown page has none either.

## Designs and decks

Mark HTML or React screens as artboards for a design canvas, or sections as slides for a deck.
See `design`.

## When pages are off

The organization can disable pages with `artifacts.pages`, which refuses `publish`.
Say so, and leave the file in the workspace.
