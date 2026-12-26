// @vitest-environment happy-dom
import { act, createElement, type ComponentType, type ReactNode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// A tap that was on its way when a card came up allows nothing. What the cards say writes hidden characters out.

vi.mock("expo-camera", () => ({ CameraView: () => null, useCameraPermissions: () => [null, vi.fn()] }));
vi.mock("expo-linking", () => ({}));
vi.mock("expo-router", () => ({ router: {} }));
vi.mock("react-native", () => {
  type Props = { children?: ReactNode; onPress?: () => void; onPressIn?: () => void; disabled?: boolean };
  const view = ({ children }: Props) => createElement("div", null, children);
  const Pressable = ({ children, onPress, onPressIn, disabled }: Props) => createElement("button", { onClick: onPress, onMouseDown: onPressIn, disabled }, children);
  return { ActivityIndicator: () => null, Pressable, ScrollView: view, Text: view, View: view, StyleSheet: { create: <T,>(styles: T) => styles, hairlineWidth: 1 } };
});
vi.mock("./auth", () => ({ useAuth: () => ({}) }));
vi.mock("./conversation-composer", () => ({ Composer: () => null }));
vi.mock("./composer-controls", () => ({ ComposerSend: () => null, composerControls: {}, INPUT_PAD: 0 }));
vi.mock("./computer-approval", () => ({
  approveComputer: vi.fn(async () => undefined),
  reviewComputerApproval: vi.fn(async () => ({ name: "Mac\u200B mini", phoneId: "phone_1", phoneCode: "1", deviceId: "dev_1", alreadyApproved: false })),
}));
vi.mock("./connected-computer", () => ({ ConnectedComputer: () => null }));
vi.mock("./controls", () => ({ TextInput: () => null }));
vi.mock("./haptics", () => ({ haptic: vi.fn() }));
vi.mock("./icon", () => ({ Icon: () => null }));
vi.mock("./markdown", () => ({ Markdown: () => null, open: vi.fn() }));
vi.mock("./nav-row", () => ({ SessionMark: () => null }));
vi.mock("./theme", () => ({ font: {}, mono: "", text: {}, useTheme: () => ({}) }));
vi.mock("./use-code-control", () => ({ useCodeControl: vi.fn() }));
vi.mock("./use-code-draft", () => ({ useCodeDraft: vi.fn(), useCodeStores: vi.fn() }));
vi.mock("./use-now", () => ({ useNow: () => 0 }));
vi.mock("./write-consent-prompt", () => ({ WriteConsentPrompt: () => null }));

const { AIMING_MS } = await import("./aim");
const { ApprovalCard } = await import("./approval-card");
const { ApproveComputer } = await import("./approve-computer");
const { CodeApprovalCard } = await import("./code-controls");
const { approveComputer } = await import("./computer-approval");

let host: HTMLDivElement;
let root: Root;
let now = 0;
beforeEach(() => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  now = 0;
  vi.spyOn(performance, "now").mockImplementation(() => now);
  host = document.createElement("div");
  document.body.append(host);
  root = createRoot(host);
});
afterEach(async () => {
  await act(async () => root.unmount());
  host.remove();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const show = <P extends object>(card: ComponentType<P>, props: P) => act(async () => root.render(createElement(card, props)));
const button = (label: string) => {
  const found = [...host.querySelectorAll("button")].find((one) => one.textContent === label);
  expect(found, label).toBeDefined();
  return found!;
};
/** A finger's tap, `held` ms long. */
const tap = (label: string, held = 0) => act(async () => {
  button(label).dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
  now += held;
  button(label).click();
});

it("a session's request takes only a tap that was aimed at it", async () => {
  const onSubmit = vi.fn();
  const request = (requestId: string) => show(CodeApprovalCard, {
    approval: { requestId, tool: "Bash", input: { command: "ls \u202Etxt.x" }, description: "List\u200B files" } as never,
    agent: "claude", disabled: false, onSubmit,
  });
  await request("r1");
  expect(host.textContent).toContain("ls ⟨U+202E⟩txt.x");
  expect(host.textContent).toContain("List⟨U+200B⟩ files");
  await tap("Allow once");
  await tap("Always allow");
  // Down too early, up later: it was on its way to what was there before.
  await tap("Allow once", AIMING_MS);
  expect(onSubmit).not.toHaveBeenCalled();
  await tap("Allow once");
  expect(onSubmit).toHaveBeenCalledTimes(1);
  expect(onSubmit.mock.calls[0]![0]).toMatchObject({ requestId: "r1", decision: "allow" });

  // The next request in its place waits again. A deny takes effect at once.
  await request("r2");
  await tap("Allow once");
  expect(onSubmit).toHaveBeenCalledTimes(1);
  await tap("Deny");
  expect(onSubmit.mock.calls[1]![0]).toMatchObject({ requestId: "r2", decision: "deny" });
});

it("a screen reader's activation, which has no touch, always counts", async () => {
  const onSubmit = vi.fn();
  await show(CodeApprovalCard, { approval: { requestId: "r1", tool: "Bash", input: { command: "ls" } } as never, disabled: false, onSubmit });
  await act(async () => button("Allow once").click());
  expect(onSubmit).toHaveBeenCalledTimes(1);
});

it("Nexus's write takes only a tap that was aimed at it, and shows its text whole", async () => {
  const decide = vi.fn(async () => ({ kind: "refused", failure: { status: 503 } }) as never);
  await show(ApprovalCard, {
    message: {
      kind: "pending_action", card: "card_1", inChat: "approve-or-decline", detail: "It waits for you.", approveUrl: "https://nexus.test/a",
      asks: { tier: "asks-first", to: ["ada\u200B@example.com"], text: "Pay \u202E001 now." },
      write: { connector: "slack", operation: "post_message", summary: "Write\u2066 to Ada", effect: "reversible", arguments: {} },
    } as never,
    theme: {} as never, decide,
  });
  for (const said of ["Write⟨U+2066⟩ to Ada", "ada⟨U+200B⟩@example.com", "Pay ⟨U+202E⟩001 now."]) expect(host.textContent).toContain(said);
  await tap("Approve");
  expect(decide).not.toHaveBeenCalled();
  now += AIMING_MS;
  await tap("Approve");
  expect(decide).toHaveBeenCalledTimes(1);
});

it("a computer is approved only by a tap that was aimed at it", async () => {
  await show(ApproveComputer, { core: {} as never, input: { code: "123456" } as never, onScan: () => undefined, onDone: () => undefined });
  expect(host.textContent).toContain("Trust Mac⟨U+200B⟩ mini?");
  await tap("Approve computer");
  expect(approveComputer).not.toHaveBeenCalled();
  now += AIMING_MS;
  await tap("Approve computer");
  expect(approveComputer).toHaveBeenCalledTimes(1);
});
