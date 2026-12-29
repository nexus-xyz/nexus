// @vitest-environment happy-dom
import { act, createElement, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, expect, it, vi } from "vitest";
import { keepCloudStartFiles } from "./cloud-start-files";

// A list opens a served cloud session on NativeConversation, also while the files of its start are on their way.

vi.mock("react-native", () => {
  const view = ({ children }: { children?: ReactNode }) => createElement("div", null, children);
  const FlatList = ({ ListHeaderComponent }: { ListHeaderComponent?: ReactNode }) => createElement("div", null, ListHeaderComponent);
  return { FlatList, Keyboard: {}, Pressable: view, Text: view, View: view, StyleSheet: { create: <T,>(styles: T) => styles, absoluteFill: {}, hairlineWidth: 1 } };
});
const core = vi.hoisted(() => ({ cloudSession: vi.fn(), me: () => new Promise(() => undefined) }));
const controls = vi.hoisted(() => ({ holdSend: undefined as boolean | undefined }));
const view = vi.hoisted(() => ({ events: [], thread: { status: "running", agent: "codex", model: null, personId: "u_1", totals: {} }, keyHeld: true, linked: false, live: "live", computerId: "cm_1" }));
const router = vi.hoisted(() => ({ push: vi.fn() }));
vi.mock("expo-router", () => ({ router, useNavigation: () => ({}) }));
vi.mock("expo-router/react-navigation", () => ({ DrawerActions: {} }));
vi.mock("react-native-safe-area-context", () => ({ useSafeAreaInsets: () => ({ bottom: 0 }) }));
vi.mock("@nexus/kit/session-history", () => ({ originLabel: () => "Cloud" }));
vi.mock("@nexus/kit/synced-timeline", () => ({ syncedTimeline: () => ({ events: [], images: [], turnEnds: [] }) }));
vi.mock("@/screen-keyboard", () => ({ ScreenKeyboardAvoidingView: ({ children }: { children?: ReactNode }) => createElement("div", null, children) }));
const kept = vi.hoisted(() => new Map<string, unknown>());
vi.mock("./store", () => ({ load: (key: string) => kept.get(key), saveNow: (key: string, value: unknown) => kept.set(key, value), removeNow: (key: string) => kept.delete(key) }));
vi.mock("@/auth", () => ({ useAuth: () => ({ org: "acme" }), useCore: () => core, useStored: () => ({ load: () => undefined, save: () => undefined }) }));
vi.mock("@/answer-rating-footer", () => ({ AnswerRatingFooter: () => null }));
vi.mock("@/use-answer-ratings", () => ({ answerRatingsOn: false, useAnswerRatings: () => ({}) }));
vi.mock("@/code-controls", () => ({ CodeControls: ({ holdSend, notice }: { holdSend?: boolean; notice?: ReactNode }) => {
  controls.holdSend = holdSend;
  return createElement("div", null, notice);
} }));
vi.mock("@/code-reader", () => ({ useReader: () => ({ state: { kind: "loading" } }), useSyncedThread: () => view, useUnconfirmedApprover: () => undefined }));
vi.mock("@/code-sessions", () => ({ agentName: () => "Codex", costText: () => null, latestTitle: () => undefined, STATUS_WORDS: {}, unreadCounts: () => ({}) }));
vi.mock("@/session-activity", () => ({ turnStartedAt: () => null }));
vi.mock("@/code-timeline", () => ({ foldTimeline: () => [], TRANSCRIPT_VIEWS: [] }));
vi.mock("@/code-timeline-view", () => ({ TimelineItemView: () => null }));
vi.mock("@/list", () => ({ Blank: () => null, Loading: () => null, Row: ({ label, onPress }: { label: string; onPress: () => void }) => createElement("button", { onClick: onPress }, label) }));
vi.mock("@/models", () => ({ nameOf: () => "", useModels: () => [] }));
vi.mock("@/theme", () => ({ font: {}, text: {}, useTheme: () => ({}) }));
vi.mock("@/native-session-header", () => ({ NativeSessionHeader: () => null }));
vi.mock("@/computers", () => ({ useComputerSession: () => ({}), useOptionalComputerState: () => ({}) }));
vi.mock("@/computer-status", () => ({ linkStateText: () => "" }));
vi.mock("@/use-computer-links", () => ({ useComputerLinkState: () => undefined }));
vi.mock("@/use-session-server", () => ({ useCloudMachine: () => true, useServedSession: () => ({ server: { identity: () => ({}) }, computerId: "cm_1" }) }));
vi.mock("@/use-server-thread", () => ({ useServerThread: () => view }));
vi.mock("@/remote-settings-ui", () => ({ SettingsChip: () => null }));
vi.mock("@/session-handoff", () => ({ handoffPrompt: () => "" }));
vi.mock("@/session-settings-sheet", () => ({ SessionSettingsSheet: () => null }));
vi.mock("@/use-command-model", () => ({ useCommandModel: () => undefined }));
vi.mock("@/composer-controls", () => ({ composerControls: {} }));
vi.mock("@/provider-mark", () => ({ ProviderMark: () => null }));
vi.mock("@/model-label", () => ({ chipModelName: () => "" }));
vi.mock("@/icon", () => ({ Icon: () => null }));
vi.mock("@/haptics", () => ({ haptic: vi.fn() }));
vi.mock("@/read-only-workbench", () => ({ terminalCommands: () => [] }));
vi.mock("@/hidden-authors", () => ({ hiddenBy: () => undefined }));
vi.mock("@/hidden-notice", () => ({ HiddenNotice: () => null }));
vi.mock("@/team-sessions", () => ({ sessionReportTarget: vi.fn(), threadHideTarget: vi.fn(), threadKeys: vi.fn() }));
vi.mock("@/use-hidden-authors", () => ({ useHiddenAuthors: () => ({ hidden: [] }) }));
vi.mock("@/use-push", () => ({ usePushAsk: () => undefined }));
vi.mock("@/top-bar", () => ({ EdgeFade: () => null }));
vi.mock("@/end-to-end-org", () => ({ useKeysMove: () => false }));

const { NativeConversation } = await import("./native-conversation");

afterEach(() => vi.unstubAllGlobals());

it("holds a message while the start's files are on their way, and offers Retry when they fail", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  const machine = { id: "cm_1", state: "ready", hostOnline: true };
  const first = Promise.withResolvers<unknown>();
  core.cloudSession.mockReturnValueOnce(first.promise).mockResolvedValue({ state: "running", threadId: "t_1", machine });
  const send = vi.fn(async () => undefined);
  keepCloudStartFiles(core as never, "cs_1", [{ name: "notes.txt", mimeType: "text/plain", bytes: new Uint8Array([65]) }], send, { load: () => undefined, save: () => undefined, remove: () => undefined });
  const host = document.createElement("div");
  const root = createRoot(host);
  await act(async () => root.render(createElement(NativeConversation, { threadId: "cs_1" })));
  expect(host.textContent).toContain("Your files go in once the machine is up.");
  expect(controls.holdSend).toBe(true);

  await act(async () => first.reject(new Error("Offline")));
  expect(host.textContent).toContain("Could not send your files.");
  expect(controls.holdSend).toBe(false);
  await act(async () => [...host.querySelectorAll("button")].find((button) => button.textContent === "Retry sending files")!.click());
  expect(send).toHaveBeenCalledOnce();
  expect(host.textContent).not.toContain("files");
  expect(controls.holdSend).toBe(false);
  await act(async () => root.unmount());
});

it("opens the cloud screen's attachments for files that a closed app lost, because this composer takes none", async () => {
  vi.stubGlobal("IS_REACT_ACT_ENVIRONMENT", true);
  kept.set("draft:acme:cloud-start-files:cs_2", { names: ["notes.txt"], state: "waiting" });
  const host = document.createElement("div");
  const root = createRoot(host);
  await act(async () => root.render(createElement(NativeConversation, { threadId: "cs_2" })));
  expect(host.textContent).toContain("notes.txt wasn't sent");
  expect(controls.holdSend).toBe(false);
  await act(async () => [...host.querySelectorAll("button")].find((button) => button.textContent === "Attach again")!.click());
  expect(router.push).toHaveBeenCalledWith({ pathname: "/cloud-sessions/[id]", params: { id: "cs_2", manage: "1", attach: "1" } });
  await act(async () => root.unmount());
});
