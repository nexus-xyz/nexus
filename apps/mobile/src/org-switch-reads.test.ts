// @vitest-environment happy-dom
import { act, createElement, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// After an organization switch, a screen that stays open (Settings, a chat's model picker) shows the new
// organization's plan and models. A read of the previous organization's that answers late does not replace them.

const fixture = vi.hoisted(() => ({ core: undefined as unknown, org: "personal", disk: new Map<string, unknown>() }));
vi.mock("./auth", () => ({
  useCore: () => fixture.core,
  useStored: (kind: string, name: string) => {
    const key = `${kind}:${fixture.org}:${name}`;
    // One object per key, as useStored memoises it.
    const stores = ((globalThis as { stores?: Map<string, unknown> }).stores ??= new Map());
    if (!stores.has(key)) {
      stores.set(key, { load: () => fixture.disk.get(key), save: (value: unknown) => fixture.disk.set(key, value), remove: () => fixture.disk.delete(key) });
    }
    return stores.get(key);
  },
}));
vi.mock("expo-router", () => ({ useFocusEffect: (effect: () => void) => useEffect(effect, [effect]) }));
vi.mock("./billing", () => ({ noBilling: () => false }));
vi.mock("./plan", () => ({
  planOf: (personal: boolean) => ({ kind: personal ? "personal" : "organization" }),
  usageOf: () => undefined,
  payNoticeOf: () => undefined,
}));

const { useModelCatalog } = await import("./models");
const { usePlan } = await import("./use-plan");

type Deferred<T> = { promise: Promise<T>; resolve: (value: T) => void };
function deferred<T>(): Deferred<T> {
  let resolve!: (value: T) => void;
  return { promise: new Promise<T>((r) => { resolve = r; }), resolve };
}
const model = (id: string) => ({ id, name: id, owned_by: "x", status: "supported", surfaces: ["chat"] });

/** A Gateway client for one organization, whose model list and `me()` the test answers. */
function client(personal: boolean) {
  const models = deferred<{ data: ReturnType<typeof model>[] }>();
  const me = deferred<{ tenant: { kind: string }; permissions: string[] }>();
  return {
    core: { models: () => models.promise, me: () => me.promise, spend: () => Promise.reject(new Error("no spend")) },
    answer: (...ids: string[]) => act(async () => {
      models.resolve({ data: ids.map(model) });
      me.resolve({ tenant: { kind: personal ? "personal" : "organization" }, permissions: [] });
    }),
  };
}

let root: Root;
let shown: { models: string[]; plan: string };
function Screen() {
  const { models } = useModelCatalog(fixture.core as never);
  const { plan } = usePlan();
  shown = { models: models.map((m) => m.id), plan: plan.kind };
  return null;
}
const render = () => act(async () => root.render(createElement(Screen)));

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  fixture.disk.clear();
  (globalThis as { stores?: Map<string, unknown> }).stores = new Map();
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("keeps the new organization's plan and models when the previous one's answer late", async () => {
  const personal = client(true);
  fixture.core = personal.core;
  fixture.org = "personal";
  await render();

  // Switch while Personal's reads are still out.
  const acme = client(false);
  fixture.core = acme.core;
  fixture.org = "acme";
  await render();
  await acme.answer("acme/model");
  expect(shown).toEqual({ models: ["nexus/auto", "acme/model"], plan: "organization" });

  await personal.answer("personal/model");
  expect(shown).toEqual({ models: ["nexus/auto", "acme/model"], plan: "organization" });
  // Each organization's answer is still kept under its own name, for its next open.
  expect(fixture.disk.get("cache:personal:plan")).toEqual(expect.objectContaining({ plan: { kind: "personal" } }));
  expect(fixture.disk.get("cache:personal:models")).toEqual([expect.objectContaining({ id: "nexus/auto" }), expect.objectContaining({ id: "personal/model" })]);
});

it("shows the new organization's kept models, not the previous one's, until Gateway answers", async () => {
  fixture.disk.set("cache:acme:models", [model("nexus/auto"), model("acme/kept")]);
  const personal = client(true);
  fixture.core = personal.core;
  fixture.org = "personal";
  await render();
  await personal.answer("personal/model");
  expect(shown.models).toEqual(["nexus/auto", "personal/model"]);

  fixture.core = client(false).core;
  fixture.org = "acme";
  await render();
  expect(shown.models).toEqual(["nexus/auto", "acme/kept"]);
});
