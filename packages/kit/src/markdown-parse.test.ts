import { describe, expect, it } from "vitest";
import { parseMarkdownBlocks, parseMarkdownInline, SHORT_URL_CHARS, shortUrl } from "./markdown-parse";

describe("parseMarkdownBlocks", () => {
  it("reads the blocks an answer is made of", () => {
    const source = [
      "## Plan",
      "First line.",
      "- one",
      "* two",
      "3. three",
      "4) four",
      "> a quote",
      "> goes on",
      "```ts",
      "const x = 1;",
      "```",
      "| a | b |",
      "|:-:|--:|",
      "| 1 | 2 |",
      "$$ e = mc^2 $$",
    ].join("\n");
    expect(parseMarkdownBlocks(source)).toEqual([
      { kind: "heading", level: 2, text: "Plan" },
      { kind: "paragraph", text: "First line." },
      { kind: "list", ordered: false, start: 1, items: [{ text: "one" }, { text: "two" }] },
      { kind: "list", ordered: true, start: 3, items: [{ text: "three" }, { text: "four" }] },
      { kind: "quote", text: "a quote goes on" },
      { kind: "code", language: "ts", code: "const x = 1;", closed: true },
      { kind: "table", head: ["a", "b"], align: ["center", "right"], rows: [["1", "2"]] },
      { kind: "math", tex: " e = mc^2 " },
    ]);
  });

  it("keeps a fence the stream has not closed yet, as code", () => {
    expect(parseMarkdownBlocks("Here:\n```py\nprint(1)")).toEqual([
      { kind: "paragraph", text: "Here:" },
      { kind: "code", language: "py", code: "print(1)", closed: false },
    ]);
  });

  it("reads rules: ---, *** and ___", () => {
    expect(parseMarkdownBlocks("above\n---\nbelow\n* * *\n___")).toEqual([
      { kind: "paragraph", text: "above" },
      { kind: "rule" },
      { kind: "paragraph", text: "below" },
      { kind: "rule" },
      { kind: "rule" },
    ]);
  });

  it("nests indented items under the item above, of either kind", () => {
    const [list] = parseMarkdownBlocks("- Item one\n  - Nested item\n    1. Deeper\n  - Another nested item\n- Item two");
    expect(list).toEqual({
      kind: "list",
      ordered: false,
      start: 1,
      items: [
        {
          text: "Item one",
          children: {
            ordered: false,
            start: 1,
            items: [{ text: "Nested item", children: { ordered: true, start: 1, items: [{ text: "Deeper" }] } }, { text: "Another nested item" }],
          },
        },
        { text: "Item two" },
      ],
    });
  });

  it("reads task lists, checked and not", () => {
    const [list] = parseMarkdownBlocks("- [x] Open Nexus on mobile\n- [ ] Send a test message\n- plain");
    expect(list).toMatchObject({ items: [{ text: "Open Nexus on mobile", checked: true }, { text: "Send a test message", checked: false }, { text: "plain" }] });
  });

  it("reads an empty item, and stays fast on a long line of spaces that is not an item", () => {
    expect(parseMarkdownBlocks("- one\n-   ")).toMatchObject([{ kind: "list", items: [{ text: "one" }, { text: "" }] }]);
    const line = `* ${" ".repeat(50_000)}x\ry`;
    const started = performance.now();
    expect(parseMarkdownBlocks(line)).toEqual([{ kind: "paragraph", text: line }]);
    expect(performance.now() - started).toBeLessThan(1_000);
  });
});

describe("parseMarkdownInline", () => {
  it("reads code, bold holding code, both italics, strikethrough, math and links", () => {
    expect(parseMarkdownInline("Run `npm i`, **set `X`**, _go_, *now*, ~~not this~~: $x^2$ [docs](https://nexus.xyz)")).toEqual([
      { kind: "text", text: "Run " },
      { kind: "code", text: "npm i" },
      { kind: "text", text: ", " },
      { kind: "strong", children: [{ kind: "text", text: "set " }, { kind: "code", text: "X" }] },
      { kind: "text", text: ", " },
      { kind: "em", children: [{ kind: "text", text: "go" }] },
      { kind: "text", text: ", " },
      { kind: "em", children: [{ kind: "text", text: "now" }] },
      { kind: "text", text: ", " },
      { kind: "strike", children: [{ kind: "text", text: "not this" }] },
      { kind: "text", text: ": " },
      { kind: "math", text: "x^2" },
      { kind: "text", text: " " },
      { kind: "link", label: "docs", href: "https://nexus.xyz" },
    ]);
  });

  it("reads images, which are never mistaken for a link after a stray !", () => {
    expect(parseMarkdownInline("See ![Placeholder image](https://via.placeholder.com/150) here")).toEqual([
      { kind: "text", text: "See " },
      { kind: "image", alt: "Placeholder image", src: "https://via.placeholder.com/150" },
      { kind: "text", text: " here" },
    ]);
  });

  it("reads [n] citations", () => {
    expect(parseMarkdownInline("Sessions expire [2].")).toEqual([
      { kind: "text", text: "Sessions expire " },
      { kind: "cite", n: 2 },
      { kind: "text", text: "." },
    ]);
  });

  it("leaves prices, a lone star and a spaced product as text, and links as written", () => {
    expect(parseMarkdownInline("$5 and $10")).toEqual([{ kind: "text", text: "$5 and $10" }]);
    expect(parseMarkdownInline("$5 and $10; `$x$`")).toEqual([{ kind: "text", text: "$5 and $10; " }, { kind: "code", text: "$x$" }]);
    expect(parseMarkdownInline("2 * 3 * 4")).toEqual([{ kind: "text", text: "2 * 3 * 4" }]);
    expect(parseMarkdownInline("[x](javascript:alert(1))")[0]).toMatchObject({ kind: "link", label: "x", href: "javascript:alert(1" });
  });
});

describe("underscores inside a word", () => {
  it("stay text, as in CommonMark: snake_case and long_identifiers never turn italic", () => {
    expect(parseMarkdownInline("a very_long_identifier_here and snake_case")).toEqual([{ kind: "text", text: "a very_long_identifier_here and snake_case" }]);
    expect(parseMarkdownInline("an _emphasised_ word")).toEqual([{ kind: "text", text: "an " }, { kind: "em", children: [{ kind: "text", text: "emphasised" }] }, { kind: "text", text: " word" }]);
  });
});

describe("long links", () => {
  const connect = "https://dev.nexus.inc/app?next=%2Fsettings%2Fconnectors%3Fopen%3Dgmail#gmail";

  it("reads a URL as its host and a short path, as GPUI's short_links does", () => {
    expect(SHORT_URL_CHARS).toBe(40);
    expect(shortUrl(connect)).toBe("dev.nexus.inc/app…");
    expect(shortUrl("https://www.example.com/")).toBe("example.com");
    expect(shortUrl("https://github.com/nexus-xyz/nexus/pull/23029")).toBe("github.com/nexus-xyz/nexus/pull/23029");
    expect(shortUrl("https://tracker.example.com/team/issue/T-1234/show-long-links")).toBe("tracker.example.com/team/issue/T-1234…");
    expect(shortUrl("https://example.com/a-very-long-first-segment-that-does-not-fit-at-all")).toBe("example.com/…");
  });

  it("makes a bare URL a link with a short label that opens the full URL", () => {
    expect(parseMarkdownInline(`Conéctala aquí: ${connect}`)).toEqual([
      { kind: "text", text: "Conéctala aquí: " },
      { kind: "link", label: "dev.nexus.inc/app…", href: connect, bare: true },
    ]);
    expect(parseMarkdownInline("See https://example.com/a.")).toEqual([{ kind: "text", text: "See " }, { kind: "link", label: "example.com/a", href: "https://example.com/a", bare: true }, { kind: "text", text: "." }]);
    expect(parseMarkdownInline(`<${connect}>`)).toEqual([{ kind: "link", label: "dev.nexus.inc/app…", href: connect, bare: true }]);
    expect(parseMarkdownInline("**https://example.com/a**")).toEqual([{ kind: "strong", children: [{ kind: "link", label: "example.com/a", href: "https://example.com/a", bare: true }] }]);
  });

  it("keeps a link's own label, and reads one labelled by its URL short", () => {
    expect(parseMarkdownInline("[the issue](https://tracker.example.com/x/issue/T-1)")).toEqual([{ kind: "link", label: "the issue", href: "https://tracker.example.com/x/issue/T-1" }]);
    expect(parseMarkdownInline(`[${connect}](${connect})`)).toEqual([{ kind: "link", label: "dev.nexus.inc/app…", href: connect, bare: true }]);
  });

  it("leaves a URL in code, or inside a word, as written", () => {
    expect(parseMarkdownInline("Run `open https://example.com/x` now")).toEqual([{ kind: "text", text: "Run " }, { kind: "code", text: "open https://example.com/x" }, { kind: "text", text: " now" }]);
    expect(parseMarkdownInline("xhttps://example.com")).toEqual([{ kind: "text", text: "xhttps://example.com" }]);
  });
});
