import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { APP_GROUP, draftOf, INBOX_LIMITS, parseImport } from "./share-inbox";
import { actionOf, REQUEST_MAX_AGE_MS } from "./system-actions";

const NOW = Date.parse("2026-12-08T12:00:00Z");

const request = (patch: Record<string, unknown> = {}) => JSON.stringify({ version: 1, action: "photo", createdAt: new Date(NOW - 1000).toISOString(), ...patch });

const source = (path: string) => readFileSync(fileURLToPath(new URL(path, import.meta.url)), "utf8");

describe("actionOf", () => {
  it("reads the actions the intents write", () => {
    expect(actionOf(request(), NOW)).toBe("photo");
    expect(actionOf(request({ action: "ask" }), NOW)).toBe("ask");
  });

  it("ignores no request, an unknown action, another version and broken JSON", () => {
    expect(actionOf(null, NOW)).toBeNull();
    expect(actionOf(request({ action: "send" }), NOW)).toBeNull();
    expect(actionOf(request({ version: 2 }), NOW)).toBeNull();
    expect(actionOf("{", NOW)).toBeNull();
    expect(actionOf("null", NOW)).toBeNull();
  });

  it("ignores a request too old, from the future, or with no time", () => {
    expect(actionOf(request({ createdAt: new Date(NOW - REQUEST_MAX_AGE_MS - 1).toISOString() }), NOW)).toBeNull();
    expect(actionOf(request({ createdAt: new Date(NOW + 5 * 60_000).toISOString() }), NOW)).toBeNull();
    expect(actionOf(request({ createdAt: undefined }), NOW)).toBeNull();
    expect(actionOf(request({ createdAt: new Date(NOW - REQUEST_MAX_AGE_MS + 1000).toISOString() }), NOW)).toBe("photo");
  });
});

describe("Ask Nexus with words or a link", () => {
  it("writes an import the Share review reads", () => {
    // The manifest `NexusIntake.save` writes: no photos and nothing skipped.
    const written = JSON.stringify({
      version: 1,
      id: "5E2B1C9A-0000-4000-8000-000000000001",
      createdAt: "2026-12-08T11:59:59Z",
      account: "acct",
      fingerprint: "ab",
      text: "What does this say?",
      urls: ["https://example.com/post"],
      images: [],
      skipped: [],
    });
    const shared = parseImport("5E2B1C9A-0000-4000-8000-000000000001", written);
    expect(shared && draftOf(shared)).toBe("What does this say?\n\nhttps://example.com/post");
  });
});

describe("the intents, the module and the Share inbox agree", () => {
  const intake = source("../targets/controls/_shared/NexusIntake.swift");
  const module = source("../modules/share-inbox/ios/ShareInboxModule.swift");
  const constant = (name: string) => intake.match(new RegExp(`static let ${name} = ([^\\n]+)`))?.[1].trim();

  it("on the App Group and the inbox's limits", () => {
    expect(JSON.parse(constant("appGroup") ?? "null")).toBe(APP_GROUP);
    for (const name of ["imports", "textCharacters", "urls", "days"] as const) {
      expect([name, Number(constant(name)?.replace(/_/g, ""))]).toEqual([name, INBOX_LIMITS[name]]);
    }
  });

  it("on the request file and the notification", () => {
    expect(intake).toContain('"intent-request.json"');
    expect(module).toContain('"intent-request.json"');
    const name = intake.match(/Notification\.Name\("([^"]+)"\)/)?.[1];
    expect(name).toBeTruthy();
    expect(module).toContain(`Notification.Name("${name}")`);
  });

  it("on the actions", () => {
    for (const action of ["ask", "photo"]) expect(intake).toContain(`case ${action}\n`);
  });
});
