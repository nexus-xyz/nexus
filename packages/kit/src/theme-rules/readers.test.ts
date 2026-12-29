// The hand-written readers, the page notice and the JSON text, with the cases the Rust crate's own tests use
// (crates/nexus-theme-rules/tests/hand_readers.rs and src/page_notice_tests.rs).
import { describe, expect, it } from "vitest";
import { isSlug } from "./account";
import { nameOk } from "./account-theme";
import { fixed, parseCss, toHex } from "./colour";
import { serdeText } from "./json";
import { httpsDomain } from "./layout";
import { decide, pageHost, themePage, trusted } from "./page-notice";

describe("the hand-written readers", () => {
  it("reads an https host only in its plain form", () => {
    const accepted: [string, string][] = [
      ["https://arxiv.org/list/cs.AI/recent", "arxiv.org"],
      [" HTTPS://ArXiv.ORG:443?q#f ", "arxiv.org"],
      ["https://my_host.example.", "my_host.example."],
      ["https://arxiv.org:8443/", "arxiv.org"],
      // A local-sounding label that is not the last one is a public name.
      ["https://localhost.example/", "localhost.example"],
      ["https://local.example", "local.example"],
      ["https://internal.lan.example/", "internal.lan.example"],
      ["https://b\u{fc}cher.example/", "b\u{fc}cher.example"],
      ["https://B\u{dc}CHER.example", "b\u{fc}cher.example"],
      ["https://xn--bcher-kva.example", "xn--bcher-kva.example"],
      ["https://XN--nxasmq6b.example", "xn--nxasmq6b.example"],
      ["https://\u{65e5}\u{672c}.example", "\u{65e5}\u{672c}.example"],
      ["https://\u{939}\u{93f}\u{902}\u{926}\u{940}.example", "\u{939}\u{93f}\u{902}\u{926}\u{940}.example"],
    ];
    for (const [address, host] of accepted) expect(httpsDomain(address), address).toBe(host);
    const refused = [
      "http://arxiv.org", "javascript:alert(1)", "https://", "https://:443", "https://user:pass@arxiv.org",
      "https://@arxiv.org", "https://arxiv.org\\@evil.example", "https://arxiv.org:99999", "https://a..b",
      "https://%61rxiv.org", "https://b%C3%BCcher.example", "https://xn--.example", "https://xn--b\u{fc}cher.example",
      "https://b\u{fc}cher\u{3002}example", "https://\u{2603}.example", "https://b\u{fc}cher .example",
      "https:b\u{fc}cher.example", "https://b\u{fc}cher.example\\x", "https://1.2.3", "https://0x7f.0.0.1",
      "https://010.0.0.1", "https://1.2.3.4.", "https://[::1]/",
      // No IP address, and no name only the local network answers.
      "https://10.0.0.1/", "https://127.0.0.1:8443/", "https://localhost/", "https://LOCALHOST:8443/",
      "https://app.localhost./", "https://printer.local/", "https://Printer.LOCAL./", "https://intranet/",
      "https://intranet./", "https://wiki.internal/", "https://router.home.arpa/", "https://nas.lan/",
      // A last label in Unicode: a compatibility form the browser maps to `local` or a digit, or any other.
      "https://app.\u{ff4c}\u{ff4f}\u{ff43}\u{ff41}\u{ff4c}/", "https://\u{ff11}\u{ff12}\u{ff17}.0.0.\u{ff11}/",
      "https://example.\u{65e5}\u{672c}/",
    ];
    for (const address of refused) expect(httpsDomain(address), address).toBeNull();
  });

  it("reads CSS colours as the server patterns do", () => {
    const hex = (text: string) => {
      const colour = parseCss(text);
      return colour && toHex(colour);
    };
    expect(hex("#ABC")).toBe("#aabbcc");
    expect(hex(" #11223380 ")).toBe("#11223380");
    expect(hex("rgb(255 0 0)")).toBe("#ff0000");
    expect(hex("RGBA(255,0 , 0,50%)")).toBe("#ff000080");
    expect(hex("rgb(100% 0% 0% / .5)")).toBe("#ff000080");
    expect(hex("rgb(1. .5 +2)")).toBe("#010102");
    expect(hex("oklch(100% 0 0deg)")).toBe("#ffffff");
    expect(hex("o\u{212a}lch(0 0 0 / 1)")).toBe("#000000");
    const refused = [
      "#abcde", "#ggg", "rgb(255 0)", "rgb(2550 0)", "rgb(255 0 0 0.5)", "rgb(255 0 0))", "rgb(.  0 0)",
      "rgb(255 0 0) x", "oklch(0.5 0.1% 120)", "oklch(0.5,0.1,120)", "oklch(1.5 0 0)", "oklch(0.5 0.6 0)",
      "oklch(0.5 0.1 120turn)", "red", "\u{feff}#ffffff",
    ];
    for (const text of refused) expect(hex(text), text).toBeNull();
  });

  it("reads names and slugs as the server patterns do", () => {
    for (const name of ["Paper", "Caf\u{e9} 2", "\u{65e5}\u{672c}", "2 o'clock_v.1-b", "\u{661}x"]) expect(nameOk(name), name).toBe(true);
    for (const name of ["", " x", "-x", "a\u{301}", "a!", "a\n", "x".repeat(41)]) expect(nameOk(name), name).toBe(false);
    for (const slug of ["a", "graphite", "a-1", `a${"b".repeat(63)}`]) expect(isSlug(slug), slug).toBe(true);
    for (const slug of ["", "1a", "-a", "A", "a_b", "\u{e9}", `a${"b".repeat(64)}`]) expect(isSlug(slug), slug).toBe(false);
  });

  it("writes a ratio as Rust's {:.N} does: ties to even", () => {
    expect(fixed(4.475, 2)).toBe((4.475).toFixed(2)); // 4.475 is a little below the tie as a double
    expect(fixed(1.25, 1)).toBe("1.2");
    expect(fixed(1.35, 1)).toBe("1.4");
    expect(fixed(4.5, 0)).toBe("4");
    expect(fixed(20.999, 2)).toBe("21.00");
  });

  it("writes JSON as serde_json does", () => {
    expect(serdeText({ b: [1, 0.5, -0, 1e-7, 1e-5, "\u0001\"\\/\u007f"], a: null })).toBe('{"b":[1,0.5,-0.0,1e-7,0.00001,"\\u0001\\"\\\\/\u007f"],"a":null}');
  });
});

describe("the page notice", () => {
  const theme = (url: string, onStart?: boolean) => ({
    version: 1,
    name: "Research",
    dark: { "nx-bg": "#000000" },
    layout: { focus: { tool: "browser", url, ...(onStart === undefined ? {} : { openOnStart: onStart }) } },
  });
  const page = (url: string) => themePage("custom-research", theme(url))!;

  it("asks nothing about a theme without a page", () => {
    expect(themePage("custom-plain", { version: 1, name: "Plain", layout: { focus: { tool: "terminal" } } })).toBeNull();
    expect(themePage("custom-plain", { name: "Plain" })).toBeNull();
    for (const arrival of ["picked", "synced"] as const) expect(decide(null, false, null, arrival)).toBe("nothing");
  });

  it("trusts only Nexus's and verified catalog themes", () => {
    expect(trusted("nexus") && trusted("verified")).toBe(true);
    expect(trusted("community") || trusted("") || trusted(null)).toBe(false);
  });

  it("opens a trusted theme's page, and an agreed page, without asking", () => {
    const research = page("https://arxiv.org/list/cs.AI/recent");
    for (const arrival of ["picked", "synced"] as const) {
      expect(decide(research, true, null, arrival)).toBe("open");
      expect(decide(research, false, "agreed", arrival)).toBe("open");
    }
    expect(decide(research, false, null, "picked")).toBe("ask");
  });

  it("asks again about a changed theme or page", () => {
    const first = page("https://arxiv.org/list/cs.AI/recent");
    expect(page("https://arxiv.example/list").hash).not.toBe(first.hash);
    const recoloured = theme("https://arxiv.org/list/cs.AI/recent");
    recoloured.dark["nx-bg"] = "#111111";
    expect(themePage("custom-research", recoloured)!.hash).not.toBe(first.hash);
  });

  it("holds a synced theme's page until the person opens it", () => {
    const research = page("https://arxiv.org/list/cs.AI/recent");
    expect(decide(research, false, null, "synced")).toBe("offer");
    expect(decide(research, false, "not_now", "synced")).toBe("closed");
    expect(decide(research, false, "not_now", "picked")).toBe("ask");
    const later = themePage("custom-research", theme("https://arxiv.org/", false))!;
    expect(later.onStart).toBe(false);
    expect(decide(later, false, null, "picked")).toBe("ask");
    expect(decide(later, false, null, "synced")).toBe("nothing");
  });

  it("shows the host and never the path", () => {
    expect(pageHost(page("https://Arxiv.org./list/cs.AI/recent?q=1#top"))).toBe("arxiv.org");
    expect(pageHost(page("https://arxiv.org:8443/x"))).toBe("arxiv.org");
  });
});
