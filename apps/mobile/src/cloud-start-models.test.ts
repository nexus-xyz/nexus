// @vitest-environment happy-dom
import { agentEntry, createCoreClient, type CoreClient } from "@nexus/kit";
import { act, createElement, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { keepCloudDraft } from "./connection-intent";

let core: CoreClient;
const stored = { load: () => undefined, save: vi.fn() };
const ask = vi.fn(async () => true);
const box = ({ children }: { children: ReactNode }) => children;
const button = ({ label, onPress, disabled }: { label: string; onPress: () => void; disabled: boolean }) =>
  createElement("button", { onClick: onPress, disabled }, label);
vi.mock("./auth", () => ({ useCore: () => core, useAuth: () => ({}), useStored: () => stored }));
vi.mock("expo-router", () => ({ router: { replace: vi.fn(), push: vi.fn() }, Stack: { Screen: () => null }, useIsFocused: () => true }));
const alert = vi.hoisted(() => vi.fn());
vi.mock("react-native", () => ({ Alert: { alert }, Keyboard: { dismiss: vi.fn() }, ScrollView: box, useWindowDimensions: () => ({ height: 800 }) }));
vi.mock("./list", () => ({ Page: box, Section: box, Row: button, Loading: () => null, Footnote: box, Field: ({ value }: { value: string }) => value }));
vi.mock("./sheet", () => ({
  Sheet: ({ visible, children }: { visible: boolean; children: ReactNode }) => visible ? createElement("section", null, children) : null,
  SheetRow: button, SheetTitle: box,
}));
vi.mock("./haptics", () => ({ haptic: vi.fn() }));
vi.mock("./provider-mark", () => ({ ProviderMark: () => null }));
vi.mock("./cloud-attachment-controls", () => ({ CloudAttachButton: () => null, CloudAttachmentTray: () => null, useCloudAttachments: () => ({ items: [] }) }));
vi.mock("./cloud-start-record", () => ({ useStartRecords: () => stored }));
vi.mock("./cloud-repo-picker-row", () => ({ CloudRepoPickerRow: () => null }));
vi.mock("./cloud-project-picker-row", () => ({ useCloudProjectPicker: () => ({}), CloudProjectPickerRow: () => null }));
vi.mock("./consent-sheet", () => ({ keptConsent: stored, useConsentQuestion: () => ({ ask }) }));
vi.mock("./use-cloud-steer", () => ({ createCloudSteer: vi.fn() }));
vi.mock("./web-links", () => ({ openWeb: vi.fn() }));

const { default: NewCloudSession } = await import("./app/(app)/(main)/cloud-sessions/new");
const { useCloud } = await import("./cloud-store");
const { useCloudStartResults } = await import("./cloud-start-result");
const { router } = await import("expo-router");
let refresh: () => void;
function Screen({ left = false }: { left?: boolean }) {
  refresh = useCloud(core, false).refresh;
  useCloudStartResults(core);
  return left ? null : createElement(NewCloudSession);
}
const leave = () => act(async () => root.render(createElement(Screen, { left: true })));

const catalog = [
  { id: "zai/glm-5.3", name: "GLM", owned_by: "zai", openWeights: true, surfaces: ["chat"] },
  { id: "openai/gpt", name: "GPT", owned_by: "openai", surfaces: ["openai_responses"] },
  { id: "anthropic/claude", name: "Claude", owned_by: "anthropic", surfaces: ["anthropic_messages"] },
].map((model) => ({ ...model, status: "supported", allowed: true }));
let enabledCloudAgents: unknown;
let root: Root;
let page: HTMLDivElement;
const posts = vi.fn();
const sessions = vi.fn();
const keys: (string | null)[] = [];
const row = (label: string) => [...page.querySelectorAll("button")].find((item) => item.textContent === label);
const tap = async (label: string) => { await act(async () => row(label)!.click()); };
const open = async (agents: unknown) => {
  enabledCloudAgents = agents;
  await act(async () => root.render(createElement(Screen)));
};

beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  page = document.createElement("div");
  root = createRoot(page);
  keys.length = 0;
  core = createCoreClient({ baseUrl: "https://gateway.test", fetch: async (url, init) => {
    if (init?.method === "POST") {
      keys.push(new Headers(init.headers).get("idempotency-key"));
      return posts(JSON.parse(String(init.body))) ?? Response.json({ id: "cs_1" }, { status: 201 });
    }
    switch (new URL(String(url)).pathname) {
      case "/v1/sessions": return sessions() ?? Response.json({ sessions: [], enabledCloudAgents });
      case "/v1/cloud/machines": return Response.json({ machines: [] });
      case "/v1/models": return Response.json({ data: catalog });
      case "/v1/agents/access": return Response.json({ agents: [agentEntry(undefined, "claude")], agentSubscriptions: true });
      default: throw new Error(`Unexpected request: ${url}`);
    }
  } });
  keepCloudDraft(core, { text: "Review the setup", repo: "tools/demo" });
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it("filters the picker before choosing the default and sends only the enabled agent", async () => {
  await open(["codex", "future-agent"]);
  expect(row("GPT")).toBeDefined();
  await tap("GPT");
  expect([...page.querySelectorAll("section button")].map((item) => item.textContent)).toEqual(["GPT"]);
  await act(async () => page.querySelector<HTMLButtonElement>("section button")!.click());
  await tap("Start in Cloud");
  expect(posts).toHaveBeenCalledExactlyOnceWith({ repo: "tools/demo", prompt: "Review the setup", agent: "codex", model: "openai/gpt", payer: "nexus" });
});

it("keeps legacy choices separate from a successful empty list", async () => {
  await open(undefined);
  expect(row("Claude")).toBeDefined();
  await tap("Claude");
  expect([...page.querySelectorAll("section button")].map((item) => item.textContent)).toEqual(["Claude", "GPT"]);
  enabledCloudAgents = [];
  await act(async () => refresh());
  expect(row("Start in Cloud")?.disabled).toBe(true);
  expect(page.querySelector("section button")).toBeNull();
  expect(posts).not.toHaveBeenCalled();
});

it("does not replace a picked payer on a refresh and reuses the attempt on a deliberate retry", async () => {
  await open(["claude", "codex"]);
  await tap("Paid by");
  await tap("Your Claude plan");
  enabledCloudAgents = ["codex"];
  await act(async () => refresh());
  expect(row("Start in Cloud")?.disabled).toBe(true);
  enabledCloudAgents = ["claude", "codex"];
  await act(async () => refresh());
  posts.mockReturnValueOnce(Response.json({ error: { message: "Try again" } }, { status: 500 }));
  await tap("Start in Cloud");
  expect(posts).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ agent: "claude", payer: "plan" }));
  await tap("Start in Cloud");
  expect(keys[0]).toBeTruthy();
  expect(keys).toEqual([keys[0], keys[0]]);
});

it("blocks malformed discovery and lets the person retry without losing the draft", async () => {
  await open(["codex"]);
  enabledCloudAgents = ["codex", null];
  await act(async () => refresh());
  expect(row("Start in Cloud")?.disabled).toBe(true);
  enabledCloudAgents = ["codex"];
  await tap("Retry");
  expect(row("Start in Cloud")?.disabled).toBe(false);
  expect(page.textContent).toContain("Review the setup");
  expect(posts).not.toHaveBeenCalled();
});

it("does not submit twice while the person consents or the start is pending", async () => {
  await open(["codex"]);
  const consent = Promise.withResolvers<boolean>();
  const response = Promise.withResolvers<Response>();
  ask.mockReturnValueOnce(consent.promise);
  posts.mockReturnValueOnce(response.promise);
  await tap("Start in Cloud");
  await tap("Start in Cloud");
  expect(ask).toHaveBeenCalledOnce();
  expect(posts).not.toHaveBeenCalled();
  await act(async () => consent.resolve(true));
  expect(row("Starting…")?.disabled).toBe(true);
  await act(async () => response.resolve(Response.json({ id: "cs_1" }, { status: 201 })));
  // Navigation can take another frame after the response.
  await act(async () => row("Start in Cloud")?.click());
  expect(posts).toHaveBeenCalledOnce();
});

it("waits for discovery even if consent arrives during a refresh", async () => {
  await open(["codex"]);
  const consent = Promise.withResolvers<boolean>();
  const response = Promise.withResolvers<Response>();
  ask.mockReturnValueOnce(consent.promise);
  await tap("Start in Cloud");
  sessions.mockReturnValueOnce(response.promise);
  await act(async () => refresh());
  await act(async () => consent.resolve(true));
  expect(row("Start in Cloud")?.disabled).toBe(true);
  await act(async () => response.resolve(Response.json({ sessions: [], enabledCloudAgents: ["codex"] })));
  expect(posts).not.toHaveBeenCalled();
  expect(row("Start in Cloud")?.disabled).toBe(false);
});

it("refreshes after a refusal but does not start another agent without a choice", async () => {
  await open(["opencode", "codex"]);
  enabledCloudAgents = ["codex"];
  posts.mockReturnValueOnce(Response.json({ error: { code: "invalid_agent", message: "Agent disabled" } }, { status: 400 }));
  await tap("Start in Cloud");
  expect(sessions).toHaveBeenCalledTimes(2);
  expect(row("Start in Cloud")?.disabled).toBe(true);
  expect(posts).toHaveBeenCalledOnce();
  await tap("Choose a model");
  await tap("GPT");
  await tap("Start in Cloud");
  expect(posts).toHaveBeenCalledTimes(2);
  expect(posts).toHaveBeenLastCalledWith(expect.objectContaining({ agent: "codex", prompt: "Review the setup" }));
  expect(keys[0]).not.toBe(keys[1]);
});

it("keeps the draft and waits for another choice if a refresh removes the chosen agent during consent", async () => {
  await open(["opencode", "codex"]);
  await tap("GLM");
  await tap("GPT");
  const pending = Promise.withResolvers<boolean>();
  ask.mockReturnValueOnce(pending.promise);
  await tap("Start in Cloud");
  expect(ask).toHaveBeenCalledOnce();
  enabledCloudAgents = ["opencode"];
  await act(async () => refresh());
  await act(async () => pending.resolve(true));
  expect(posts).not.toHaveBeenCalled();
  expect(row("Start in Cloud")?.disabled).toBe(true);
  expect(page.textContent).toContain("Review the setup");
  await tap("Choose a model");
  await tap("GLM");
  await tap("Start in Cloud");
  expect(posts).toHaveBeenCalledExactlyOnceWith(expect.objectContaining({ agent: "opencode", model: "zai/glm-5.3", prompt: "Review the setup" }));
});

it("says that the session started when the person left the form, and finishes what the start does", async () => {
  const started = vi.fn();
  keepCloudDraft(core, { text: "Review the setup", repo: "tools/demo", started });
  await open(["codex"]);
  const response = Promise.withResolvers<Response>();
  posts.mockReturnValueOnce(response.promise);
  await tap("Start in Cloud");
  await leave();
  await act(async () => response.resolve(Response.json({ id: "cs_1" }, { status: 201 })));
  expect(started).toHaveBeenCalledOnce();
  expect(stored.save).toHaveBeenCalledWith(["tools/demo"]);
  expect(router.replace).not.toHaveBeenCalled();
  expect(alert).toHaveBeenCalledOnce();
  expect(alert.mock.calls[0]![0]).toBe("Cloud session started");
  alert.mock.calls[0]![2][1].onPress();
  expect(router.push).toHaveBeenCalledWith({ pathname: "/cloud-sessions/[id]", params: { id: "cs_1" } });
});

it("says why a start failed after the person left, and a new form with the same request sends the same key", async () => {
  await open(["codex"]);
  const response = Promise.withResolvers<Response>();
  posts.mockReturnValueOnce(response.promise);
  await tap("Start in Cloud");
  await leave();
  await act(async () => response.resolve(Response.json({ error: { message: "Gateway is down" } }, { status: 500 })));
  expect(alert).toHaveBeenCalledExactlyOnceWith("Cloud session may have started", "Gateway is down");
  keepCloudDraft(core, { text: "Review the setup", repo: "tools/demo" });
  await open(["codex"]);
  await tap("Start in Cloud");
  expect(keys).toEqual([keys[0], keys[0]]);
  // The session exists now, so the same request again is a new session.
  await leave();
  keepCloudDraft(core, { text: "Review the setup", repo: "tools/demo" });
  await open(["codex"]);
  await tap("Start in Cloud");
  expect(keys[2]).not.toBe(keys[0]);
});

it("says that a refused start did not start after the person left", async () => {
  await open(["codex"]);
  const response = Promise.withResolvers<Response>();
  posts.mockReturnValueOnce(response.promise);
  await tap("Start in Cloud");
  await leave();
  await act(async () => response.resolve(Response.json({ error: { code: "project_archived", message: "Archived" } }, { status: 409 })));
  expect(alert).toHaveBeenCalledExactlyOnceWith("Cloud session didn't start", "This project is archived.");
});

it("shows nothing for a start of another sign-in", async () => {
  await open(["codex"]);
  const response = Promise.withResolvers<Response>();
  posts.mockReturnValueOnce(response.promise);
  await tap("Start in Cloud");
  await act(async () => root.render(null));
  await act(async () => response.resolve(Response.json({ id: "cs_1" }, { status: 201 })));
  expect(alert).not.toHaveBeenCalled();
});
