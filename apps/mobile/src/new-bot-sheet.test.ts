// @vitest-environment happy-dom
import { createCoreClient, type CoreClient } from "@nexus/kit";
import { act, createElement, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

type Option = { id: string; label: string };
type Choice = { label: string; options: Option[]; value?: string; onChange: (id: string) => void };

let core: CoreClient;
const box = ({ children }: { children: ReactNode }) => children;
const choice = ({ label, options, value, onChange }: Choice) =>
  createElement("fieldset", { "aria-label": label }, options.map(({ id, label: text }) =>
    createElement("button", { key: id, "aria-checked": id === value, onClick: () => onChange(id) }, text)));
vi.mock("./auth", () => ({ useCore: () => core, useStored: () => ({ load: () => undefined, save: vi.fn() }) }));
vi.mock("./toast", () => ({ useToast: () => vi.fn() }));
vi.mock("react-native", () => ({ Keyboard: { dismiss: vi.fn() } }));
vi.mock("./sheet", () => ({ Sheet: box }));
vi.mock("./segmented", () => ({ Segmented: choice }));
vi.mock("./people-controls", () => ({
  SheetChoice: choice,
  SheetField: ({ accessibilityLabel, onChangeText }: { accessibilityLabel: string; onChangeText: (text: string) => void }) =>
    createElement("button", { onClick: () => onChangeText(accessibilityLabel) }, accessibilityLabel),
  SheetForm: ({ children, action, onSubmit, disabled, busy, error }: { children: ReactNode; action: string; onSubmit: () => void; disabled?: boolean; busy?: boolean; error?: string | null }) =>
    createElement("form", null, children, createElement("button", { type: "button", onClick: onSubmit, disabled: disabled || busy }, action), createElement("p", null, error)),
}));

const { NewBotSheet } = await import("./new-bot-sheet");
let root: Root;
let page: HTMLDivElement;
const posts = vi.fn();
const created = vi.fn();
const button = (label: string) => [...page.querySelectorAll("button")].find((item) => item.textContent === label);
const tap = async (label: string) => { await act(async () => button(label)!.click()); };
const REFUSED = { error: { code: "plan_agent_unsupported", message: "Your plan can't pay for a codex bot" } };

beforeEach(async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  page = document.createElement("div");
  root = createRoot(page);
  core = createCoreClient({ baseUrl: "https://gateway.test", fetch: async (_url, init) => posts(JSON.parse(String(init?.body))) });
  posts.mockImplementation((body) => body.agent === "codex" && !body.pays
    ? Response.json(REFUSED, { status: 422 })
    : Response.json({ id: "bot_1", ...body }, { status: 201 }));
  await act(async () => root.render(createElement(NewBotSheet, { visible: true, onClose: vi.fn(), admin: false, agent: "codex", onCreated: created })));
  await tap("Bot name");
  await tap("The bot's job");
});
afterEach(async () => {
  await act(async () => root.unmount());
  vi.clearAllMocks();
  vi.unstubAllGlobals();
});

it("asks who pays only after the plan is refused, and sends what the person picks", async () => {
  expect(button("Nexus credits")).toBeUndefined();
  await tap("Make bot");
  expect(posts).toHaveBeenCalledOnce();
  expect(posts.mock.calls[0]![0]).not.toHaveProperty("pays");

  const offered = ["Nexus credits", "Your organization's API key"].map(button);
  expect(offered.map((item) => item?.getAttribute("aria-checked"))).toEqual(["false", "false"]);
  expect(button("Make bot")!.disabled).toBe(true);

  await tap("Your organization's API key");
  await tap("Make bot");
  expect(posts).toHaveBeenCalledTimes(2);
  expect(posts).toHaveBeenLastCalledWith(expect.objectContaining({ agent: "codex", pays: "api_key" }));
  expect(created).toHaveBeenCalledOnce();
});

it("drops the choice with the agent it was for", async () => {
  await tap("Make bot");
  await tap("Nexus credits");
  await tap("Claude Code");
  expect(button("Nexus credits")).toBeUndefined();
  await tap("Make bot");
  expect(posts.mock.calls[1]![0]).not.toHaveProperty("pays");
});

it("shows any other refusal in the server's words", async () => {
  posts.mockReturnValueOnce(Response.json({ error: { code: "bot_limit", message: "You have too many bots" } }, { status: 409 }));
  await tap("Make bot");
  expect(page.textContent).toContain("You have too many bots");
  expect(button("Nexus credits")).toBeUndefined();
});
