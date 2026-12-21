// @vitest-environment happy-dom
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

// Read aloud on a chat. Android starts its speech engine on the first call into expo-speech, `stop` included, and
// expo-speech 58 can crash the app while that engine starts. A chat that never read an answer aloud makes no call:
// signing in, leaving the screen or going to the background must not start the engine.
const native = vi.hoisted(() => ({
  stop: vi.fn(async () => undefined),
  speak: vi.fn(),
  background: undefined as ((state: string) => void) | undefined,
  focused: true,
  core: {} as object,
}));
vi.mock("expo-speech", () => ({ stop: native.stop, speak: native.speak, maxSpeechInputLength: 4000 }));
vi.mock("react-native", () => ({
  Alert: { alert: vi.fn() },
  AppState: {
    addEventListener: (_event: string, listener: (state: string) => void) => {
      native.background = listener;
      return { remove: () => undefined };
    },
  },
}));
vi.mock("./auth", () => ({ useCore: () => native.core }));
vi.mock("./screen-focus", () => ({ useScreenFocused: () => native.focused }));
vi.mock("./answer-text", () => ({ speechChunks: (text: string) => (text ? [text] : []) }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
const { useAnswerSpeech } = await import("./answer-speech");
let speech: ReturnType<typeof useAnswerSpeech>;
function Probe() {
  speech = useAnswerSpeech();
  return null;
}
let root: Root;
const render = () => act(async () => root.render(createElement(Probe)));

beforeEach(async () => {
  vi.clearAllMocks();
  Object.assign(native, { focused: true, core: {} });
  root = createRoot(document.createElement("div"));
  await render();
});
afterEach(() => act(async () => root.unmount()));

it("makes no call into the speech engine until an answer is read aloud", async () => {
  native.core = {};
  await render();
  native.focused = false;
  await render();
  await act(async () => native.background?.("background"));
  expect(native.stop).not.toHaveBeenCalled();
  expect(native.speak).not.toHaveBeenCalled();
});

it("stops what it read when the screen loses focus", async () => {
  await act(async () => speech.read("answer-1", "Hello there."));
  expect(native.speak).toHaveBeenCalledOnce();
  expect(speech.reading).toBe("answer-1");
  native.focused = false;
  await render();
  expect(native.stop).toHaveBeenCalled();
  expect(speech.reading).toBeNull();
});
