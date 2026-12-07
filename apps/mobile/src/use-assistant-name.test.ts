// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// The Assistant's name after a sign-out: the next person on this phone, in the same organization, sees their own.

type Profiles = { data: { owner: string; name: string }[] };
const fixture = vi.hoisted(() => ({
  auth: { core: undefined as unknown, org: undefined as string | undefined },
  disk: new Map<string, unknown>(),
}));
vi.mock("@/auth", () => ({
  useAuth: () => fixture.auth,
  useStored: (kind: string, name: string) => {
    const key = `${kind}:${fixture.auth.org}:${name}`;
    return { load: () => fixture.disk.get(key), save: (value: unknown) => fixture.disk.set(key, value), remove: () => fixture.disk.delete(key) };
  },
}));

const { forgetAssistantNames } = await import("./assistant-name");
const { useAssistantName } = await import("./use-assistant-name");

let root: Root;
let shown = "";
function Name() {
  shown = useAssistantName();
  return null;
}
const render = () => act(async () => root.render(createElement(Name)));
/** A Gateway client whose profile read the test answers. */
function client() {
  let answer!: (profiles: Profiles) => void;
  const read = new Promise<Profiles>((resolve) => { answer = resolve; });
  return { core: { listAgentProfiles: vi.fn(() => read) }, answer: (name: string) => act(async () => answer({ data: [{ owner: "person", name }] })) };
}
/** Signs out as AuthProvider does: the store is emptied and the kept names go. */
const signOut = () => act(async () => {
  fixture.disk.clear();
  forgetAssistantNames();
  fixture.auth = { core: null, org: undefined };
  root.render(createElement(Name));
});

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  fixture.disk.clear();
  forgetAssistantNames();
  root = createRoot(document.createElement("div"));
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.unstubAllGlobals();
});

it("reads the next person's name after a sign-out, in the same organization", async () => {
  const ana = client();
  fixture.auth = { core: ana.core, org: "acme" };
  await render();
  await ana.answer("Juno");
  expect(shown).toBe("Juno");

  await signOut();
  const ben = client();
  fixture.auth = { core: ben.core, org: "acme" };
  await render();
  expect(shown).toBe("Nexus");
  expect(ben.core.listAgentProfiles).toHaveBeenCalledOnce();
  await ben.answer("Atlas");
  expect(shown).toBe("Atlas");
});

it("drops a name that arrives after the sign-out, and keeps none on the device", async () => {
  const ana = client();
  fixture.auth = { core: ana.core, org: "globex" };
  await render();
  expect(ana.core.listAgentProfiles).toHaveBeenCalledOnce();
  await signOut();
  await ana.answer("Juno");
  expect(fixture.disk.size).toBe(0);

  const ben = client();
  fixture.auth = { core: ben.core, org: "globex" };
  await render();
  expect(shown).toBe("Nexus");
});
