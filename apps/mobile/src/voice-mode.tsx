import { requireOptionalNativeModule } from "expo";
import { setAudioModeAsync } from "expo-audio";
import type { ExpoSpeechRecognitionModuleType } from "expo-speech-recognition/build/ExpoSpeechRecognitionModule.types";
import { useCallback, useEffect, useRef, useState } from "react";
import { AccessibilityInfo, Alert, AppState, Platform } from "react-native";
import { useSharedValue, type SharedValue } from "react-native-reanimated";
import { useCore } from "@/auth";
import { haptic } from "@/haptics";
import { useScreenFocused } from "@/screen-focus";
import { agreeToVoice, keptAt, VOICE_CONSENT, voiceConsentText } from "@/dictation-consent";
import { load, removeNow, save } from "@/store";
import { createVoiceMode, hearing, SPEAKING_AUDIO, voiceOn, type Recognizer, type VoiceMode, type VoiceReply, type VoiceState } from "@/voice";
import { callWord } from "@/voice-call";
import { useAssistantName } from "@/use-assistant-name";
import { gatewaySpeaker } from "@/voice-gateway";
import { LANGUAGE, phoneSpeaker } from "@/voice-phone";
import { loadSound } from "@/voice-player";
import { speechFetcher } from "@/voice-speech";
import { open as openLink } from "@/markdown";

/**
 * A voice call in the Assistant and in Chat, drawn by the composer (`voice-composer.tsx`): expo-speech-recognition
 * turns the voice into words, on the phone when it can (`requiresOnDeviceRecognition`). The Gateway's ElevenLabs voice
 * says the answer sentence by sentence (`POST /v1/chat/voice-speech`, `voice-gateway.ts`), and expo-speech does when
 * the Gateway has none. `voice.ts` runs the turns.
 *
 * The call is tap to talk. The recognizer runs one turn at a time (`continuous: false`) and the microphone is off while
 * Nexus speaks (`SPEAKING_AUDIO`), so the speaker never feeds the recognizer. A build before this module, or Expo Go,
 * has no recognizer, so it shows no voice button.
 */
const recognizer = requireOptionalNativeModule<ExpoSpeechRecognitionModuleType>("ExpoSpeechRecognition");

/** Whether the Assistant offers voice mode: the build's flag, and the recognizer in the build. */
export const voiceAvailable = voiceOn(process.env.EXPO_PUBLIC_NEXUS_AGENT_VOICE) && recognizer !== null;

/** The recognizer for one turn after another. Results carry the best transcript only. */
function phoneRecognizer(native: ExpoSpeechRecognitionModuleType): Recognizer {
  return {
    permit: () => native.requestPermissionsAsync().then((answer) => answer.granted, () => false),
    start: ({ onDevice }) =>
      native.start({
        lang: LANGUAGE,
        interimResults: true,
        continuous: false,
        maxAlternatives: 1,
        addsPunctuation: true,
        requiresOnDeviceRecognition: onDevice,
        volumeChangeEventOptions: { enabled: true, intervalMillis: 60 },
      }),
    stop: () => native.stop(),
    abort: () => native.abort(),
  };
}

/** The person's Allow for voice mode's recognizer and voice, kept on the device. Privacy withdraws it. */
export const keptVoiceConsent = keptAt(VOICE_CONSENT, { load, save, removeNow });

/**
 * The first press says where the voice and the answers go (A11, App Review 5.1.2(i)), and listens only after Allow. It
 * asks again when the voice would go somewhere new.
 */
function allowHearing(onDevice: boolean): Promise<boolean> {
  const where = hearing(onDevice, Platform.OS);
  const { title, message } = voiceConsentText(where);
  return agreeToVoice(where, keptVoiceConsent, () =>
    new Promise((answer) =>
      Alert.alert(
        title,
        message,
        [
          { text: "Not now", style: "cancel", onPress: () => answer(false) },
          { text: "Allow", onPress: () => answer(true) },
        ],
        { cancelable: true, onDismiss: () => answer(false) },
      ),
    ),
  );
}

export interface VoiceView {
  /** Whether a call is on: the composer is then the call bar. */
  open: boolean;
  state: VoiceState;
  /** Nexus's words said so far in this turn: the thread shows only these while it speaks. */
  said: string;
  problem: string | undefined;
  /** The voice's level, 0 to 1, for the End pill's dots. */
  level: SharedValue<number>;
  /** The person muted the call: the Talk button does nothing until they unmute. */
  muted: boolean;
  toggleMute: () => void;
  /** The Gateway's voice minutes ran out during this call, and the person has not dismissed the notice. */
  usedUp: boolean;
  dismissUsedUp: () => void;
  /** Starts a call and listens at once. */
  start: () => void;
  /** The Talk button: tap to talk and tap again to send, hold while talking, or tap to talk over Nexus. */
  press: () => void;
  release: () => void;
  close: () => void;
}

/**
 * Voice mode for one screen. `ask` sends the words as a normal ask and hands on each piece of the answer as it
 * streams; `tone` is the agent profile's.
 */
export function useVoiceMode(ask: (words: string, text: (delta: string) => void) => Promise<VoiceReply>, tone?: string | null): VoiceView {
  const assistant = useAssistantName();
  const signedIn = useCore();
  const latestCore = useRef(signedIn);
  useEffect(() => {
    latestCore.current = signedIn;
  });
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<VoiceState>("ready");
  const [said, setSaid] = useState("");
  const [problem, setProblem] = useState<string>();
  const [muted, setMuted] = useState(false);
  const [usedUp, setUsedUp] = useState(false);
  const level = useSharedValue(0);
  const engine = useRef<VoiceMode>(undefined);
  const pressedAt = useRef(0);
  const latest = useRef(ask);
  useEffect(() => {
    latest.current = ask;
  });
  const focused = useScreenFocused();

  const close = useCallback(() => {
    engine.current?.end();
    engine.current = undefined;
    setOpen(false);
  }, []);

  const press = useCallback(() => {
    pressedAt.current = Date.now();
    void engine.current?.press();
  }, []);

  const start = useCallback(() => {
    if (!recognizer) return;
    engine.current?.end();
    setSaid("");
    setProblem(undefined);
    setMuted(false);
    setUsedUp(false);
    setState("ready");
    const onDevice = recognizer.supportsOnDeviceRecognition();
    engine.current = createVoiceMode(
      {
        recognizer: phoneRecognizer(recognizer),
        speaker: gatewaySpeaker({
          say: speechFetcher((request, signal) => latestCore.current.sayVoiceSpeech(request, signal)),
          load: loadSound,
          fallback: phoneSpeaker(tone),
          session: () => (Platform.OS === "ios" ? setAudioModeAsync(SPEAKING_AUDIO) : Promise.resolve()),
          usedUp: () => setUsedUp(true),
        }),
        onDevice,
        allow: () => allowHearing(onDevice),
        ask: (words, text) => latest.current(words, text),
        // A spoken yes opens the connector's card on Nexus UI's Integrations page, as the Connect card's button does.
        connect: (hint) => openLink(hint.url),
        later: (ms, run) => {
          const timer = setTimeout(run, ms);
          return () => clearTimeout(timer);
        },
      },
      {
        // A state change is felt as it shows: the composer's word and dots change in the same render.
        state: (next) => {
          if (next === "listening" || next === "speaking") haptic("selection");
          else if (next === "cant-hear") haptic("warning");
          setState(next);
        },
        // The person's words go to the thread once they are final, as their message.
        heard: () => undefined,
        said: setSaid,
        problem: setProblem,
        // The thread's answer carries the Connect card (A6·e), so the call shows none of its own.
        level: (value) => {
          level.value = value;
        },
      },
    );
    setOpen(true);
    press();
  }, [level, press, tone]);

  // The recognizer's events go to the engine, if voice mode is open. Subscribed from the start, so none comes too soon.
  useEffect(() => {
    if (!voiceAvailable || !recognizer) return;
    const subscriptions = [
      recognizer.addListener("result", (event) => engine.current?.heard.result(event.results[0]?.transcript ?? "")),
      recognizer.addListener("volumechange", (event) => engine.current?.heard.volume(event.value)),
      recognizer.addListener("error", (event) => engine.current?.heard.error(event.error)),
      recognizer.addListener("end", () => engine.current?.heard.end()),
    ];
    return () => subscriptions.forEach((subscription) => subscription.remove());
  }, []);
  // Leaving the screen or going to the background ends it. Not "inactive": iOS's permission prompt makes the app that.
  useEffect(() => {
    if (!focused) close();
  }, [focused, close]);
  useEffect(() => {
    const background = AppState.addEventListener("change", (next) => next === "background" && close());
    return () => {
      background.remove();
      engine.current?.end();
    };
  }, [close]);
  // The word is announced on a change, never while it listens: the microphone would hear it.
  useEffect(() => {
    if (open && state !== "listening") AccessibilityInfo.announceForAccessibility(callWord(state, assistant, { muted }));
  }, [open, state, assistant, muted]);

  const release = useCallback(() => engine.current?.release(Date.now() - pressedAt.current), []);
  // The engine stops listening at once when muted, and ignores Talk until unmuted.
  const toggleMute = useCallback(() => {
    const next = !muted;
    engine.current?.mute(next);
    setMuted(next);
  }, [muted]);
  const dismissUsedUp = useCallback(() => setUsedUp(false), []);
  return { open, state, said, problem, level, muted, toggleMute, usedUp, dismissUsedUp, start, press, release, close };
}
