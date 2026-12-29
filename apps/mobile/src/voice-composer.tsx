import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Pressable, StyleSheet, Text, View, type StyleProp, type TextStyle } from "react-native";
import Reanimated, { FadeIn, FadeOut, useAnimatedStyle, useReducedMotion, useSharedValue, withSpring, withTiming } from "react-native-reanimated";
import { scheduleOnRN } from "react-native-worklets";
import { ComposerSend } from "@/composer-controls";
import { haptic } from "@/haptics";
import { Icon } from "@/icon";
import { CALL, DURATION, SCALE, spring, timing } from "@/motion";
import { font, text, type Theme } from "@/theme";
import type { VoiceState } from "@/voice";
import { callDots, callWord, type CallFlags } from "@/voice-call";
import { CallDots } from "@/voice-dots";
import type { VoiceView } from "@/voice-mode";

/**
 * The composer during a call (boards M1–M5, motion MO1). In place of the placeholder, the state word. On the right, the
 * Talk button in the dictation mic's place and End in the voice button's, each pair cross-fading in a slot of its own
 * width, so nothing in the composer shifts. Mute comes before Talk only during a call. The screen puts Send after them
 * only while the person has typed. Every press gives to 0.96. Under Reduce Motion nothing scales or fades.
 */

/** The End pill's slot: the pill's width. The voice button sits at its right edge when there is no call. */
export const END_SLOT = 78;
/** The mic's slot: one 44 pt target. */
export const MIC_SLOT = 44;

const PRESS = spring({ duration: DURATION.release, dampingRatio: 1 });

/**
 * Two controls in one slot of a fixed width: `call` shows during a call and `idle` otherwise. They cross-fade with
 * scale 0.96 to 1 (in 200 ms, out 150 ms) and retarget from where they are when the call flips back mid-way.
 */
export function CallSwap({ calling, width, idle, call }: { calling: boolean; width: number; idle: ReactNode; call: ReactNode }) {
  return (
    <View style={[styles.slot, { width }]}>
      <Layer shown={!calling}>{idle}</Layer>
      <Layer shown={calling}>{call}</Layer>
    </View>
  );
}

/**
 * A control that only a call has (Mute): its slot opens when the call starts, and the control comes in as the others
 * do. When the call ends, it goes from where it is and the slot closes after it, so nothing jumps. Only the empty box
 * gets narrower; the controls stay at the right edge and the composer keeps its height.
 */
export function CallOnly({ calling, width, children }: { calling: boolean; width: number; children: ReactNode }) {
  const [kept, setKept] = useState(calling);
  const hide = useCallback(() => setKept(false), []);
  if (calling && !kept) setKept(true);
  if (!kept && !calling) return null;
  return (
    <View style={[styles.slot, { width }]}>
      <Layer shown={calling} onHidden={hide}>
        {children}
      </Layer>
    </View>
  );
}

function Layer({ shown, children, onHidden }: { shown: boolean; children: ReactNode; onHidden?: () => void }) {
  const progress = useSharedValue(onHidden ? 0 : shown ? 1 : 0);
  useEffect(() => {
    progress.set(
      withTiming(shown ? 1 : 0, timing(shown ? CALL.enter : CALL.exit, CALL.easing), (finished) => {
        if (finished && !shown && onHidden) scheduleOnRN(onHidden);
      }),
    );
  }, [shown, progress, onHidden]);
  const style = useAnimatedStyle(() => ({ opacity: progress.get(), transform: [{ scale: CALL.from + (1 - CALL.from) * progress.get() }] }));
  return (
    <Reanimated.View
      style={[styles.layer, style]}
      pointerEvents={shown ? "box-none" : "none"}
      accessibilityElementsHidden={!shown}
      importantForAccessibility={shown ? "auto" : "no-hide-descendants"}
    >
      {children}
    </Reanimated.View>
  );
}

/** Gives a little under the finger: 0.96 on a spring with no bounce, back from wherever it is. Never under Reduce Motion. */
function usePress() {
  const reduce = useReducedMotion();
  const scale = useSharedValue(1);
  const style = useAnimatedStyle(() => ({ transform: [{ scale: scale.get() }] }));
  return { style, down: () => !reduce && scale.set(withSpring(SCALE.press, PRESS)), up: () => scale.set(withSpring(1, PRESS)) };
}

/** M1: the round voice button in Send's place while the box is empty. */
export function VoiceButton({ theme, assistant, onPress }: { theme: Theme; assistant: string; onPress: () => void }) {
  return (
    <ComposerSend theme={theme} onPress={onPress} label={`Talk to ${assistant}`} hint="Starts a voice call">
      <Icon name="voice" size={17} color={theme.onPrimary} />
    </ComposerSend>
  );
}

/**
 * The Talk button, in the mic's place during a call: tap to talk and tap again to send, hold while talking, or tap to
 * talk over Nexus. It is a round button, so it never reads as the Mute toggle beside it, and it turns to the primary
 * colour while it listens. The engine ignores a press while it thinks or is muted, so it looks idle then.
 */
export function TalkButton({ view, theme, assistant }: { view: VoiceView; theme: Theme; assistant: string }) {
  const press = usePress();
  const { state } = view;
  const waiting = view.muted || state === "thinking" || state === "interrupted";
  const listening = state === "listening";
  const label = state === "listening" ? "Send what you said" : state === "speaking" ? `Talk over ${assistant}` : "Talk";
  return (
    <Pressable
      style={styles.target}
      disabled={waiting}
      onPressIn={() => {
        press.down();
        view.press();
      }}
      onPressOut={() => {
        press.up();
        view.release();
      }}
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityHint="Tap to talk and tap again to send, or hold while you talk"
      accessibilityState={{ disabled: waiting, selected: state === "listening" }}
    >
      <Reanimated.View style={[styles.round, { backgroundColor: listening ? theme.primary : theme.fill }, waiting && styles.idle, press.style]}>
        <Icon name="mic" size={18} color={listening ? theme.onPrimary : theme.foreground} />
      </Reanimated.View>
    </Pressable>
  );
}

/**
 * Mute, before Talk during a call. Muted, it shows the crossed-out mic in the failed colour; the two icons cross-fade
 * over 150 ms. The engine stops listening at once and ignores Talk until the person unmutes.
 */
export function MuteButton({ view, theme }: { view: VoiceView; theme: Theme }) {
  const press = usePress();
  const off = useSharedValue(view.muted ? 1 : 0);
  useEffect(() => {
    off.set(withTiming(view.muted ? 1 : 0, timing(CALL.word.fade, CALL.easing)));
  }, [view.muted, off]);
  const on = useAnimatedStyle(() => ({ opacity: 1 - off.get() }));
  const crossed = useAnimatedStyle(() => ({ opacity: off.get() }));
  return (
    <Pressable
      style={styles.target}
      onPressIn={press.down}
      onPressOut={press.up}
      onPress={() => {
        haptic("selection");
        view.toggleMute();
      }}
      accessibilityRole="switch"
      accessibilityLabel="Mute"
      accessibilityState={{ checked: view.muted }}
    >
      <Reanimated.View style={[styles.round, press.style]}>
        <Reanimated.View style={[styles.icon, on]}>
          <Icon name="mic" size={18} color={theme.foreground} />
        </Reanimated.View>
        <Reanimated.View style={[styles.icon, crossed]}>
          <Icon name="micOff" size={18} color={theme.danger} />
        </Reanimated.View>
      </Reanimated.View>
    </Pressable>
  );
}

/** End, with the three dots that show the state. It ends the call; an answer still coming lands in the thread. */
export function EndPill({ view, theme, flags }: { view: VoiceView; theme: Theme; flags?: CallFlags }) {
  const press = usePress();
  return (
    <Pressable
      style={styles.target}
      onPressIn={press.down}
      onPressOut={press.up}
      onPress={() => {
        haptic("tap");
        view.close();
      }}
      accessibilityRole="button"
      accessibilityLabel="End voice call"
    >
      <Reanimated.View style={[styles.end, { backgroundColor: theme.fill, borderColor: theme.border }, press.style]}>
        <CallDots mode={callDots(view.state, { ...flags, muted: view.muted })} speaking={view.state === "speaking"} level={view.level} active={view.open} theme={theme} />
        <Text style={[styles.endText, { color: theme.foreground }]} maxFontSizeMultiplier={1.3}>
          End
        </Text>
      </Reanimated.View>
    </Pressable>
  );
}

/** Holds each word at least 300 ms, so a quick Listening, Thinking, Listening never flickers. */
function useHeld(word: string) {
  const [shown, setShown] = useState(word);
  const since = useRef(0);
  useEffect(() => {
    if (word === shown) return;
    const timer = setTimeout(() => {
      since.current = Date.now();
      setShown(word);
    }, Math.max(0, CALL.word.hold - (Date.now() - since.current)));
    return () => clearTimeout(timer);
  }, [word, shown]);
  return shown;
}

/**
 * The state word over the empty box: the old word and the new one cross-fade over 150 ms, in place. Under Reduce
 * Motion it just changes. Can't hear you is in the failed colour. VoiceOver hears the state from the engine's
 * announcement and the box's hint, so the word itself is hidden from it.
 */
export function CallWord({ state, assistant, flags, theme, style }: { state: VoiceState; assistant: string; flags?: CallFlags; theme: Theme; style: StyleProp<TextStyle> }) {
  const reduce = useReducedMotion();
  const word = useHeld(callWord(state, assistant, flags));
  const alarm = word === callWord("cant-hear", assistant);
  return (
    <View style={StyleSheet.absoluteFill} pointerEvents="none" accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Reanimated.Text
        key={word}
        // Each word holds longer than its fade, so a word always leaves from full opacity.
        entering={reduce ? undefined : FadeIn.duration(CALL.word.fade).easing(CALL.easing)}
        exiting={reduce ? undefined : FadeOut.duration(CALL.word.fade).easing(CALL.easing)}
        numberOfLines={1}
        style={[style, styles.word, { color: alarm ? theme.danger : theme.muted }]}
      >
        {word}
      </Reanimated.Text>
    </View>
  );
}

const styles = StyleSheet.create({
  slot: { height: 44, justifyContent: "center" },
  layer: { ...StyleSheet.absoluteFill, flexDirection: "row", alignItems: "center", justifyContent: "flex-end" },
  target: { minWidth: 44, height: 44, alignItems: "center", justifyContent: "center" },
  round: { width: 34, height: 34, borderRadius: 17, alignItems: "center", justifyContent: "center" },
  icon: { ...StyleSheet.absoluteFill, alignItems: "center", justifyContent: "center" },
  idle: { opacity: 0.4 },
  end: { height: 34, flexDirection: "row", alignItems: "center", gap: 8, paddingHorizontal: 12, borderRadius: 17, borderWidth: StyleSheet.hairlineWidth },
  endText: { ...text.sm, fontFamily: font.medium },
  word: { position: "absolute", left: 0, right: 0 },
});
