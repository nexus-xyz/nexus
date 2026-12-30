import { useEffect } from "react";
import { StyleSheet, View } from "react-native";
import Reanimated, { useAnimatedStyle, useFrameCallback, useReducedMotion, useSharedValue, type SharedValue } from "react-native-reanimated";
import { CALL } from "@/motion";
import type { Theme } from "@/theme";
import type { CallDots as Mode } from "@/voice-call";
import { fade } from "@/voice-motion";

/** Each dot's share of the level, so the three never move as one. */
const SHARE = [0.8, 1, 0.9] as const;
/** How fast a dot's shown scale and opacity catch up with a new mode's: a change never jumps or starts from zero. */
const SETTLE = 120;

const ease = (value: number, target: number, dt: number, tau: number) => {
  "worklet";
  return value + (target - value) * (1 - Math.exp(-dt / tau));
};

/** One dot's opacity in the thinking pulse: low to full and back every 1.2 s, `k` dots behind the first. */
const pulse = (clock: number, k: number) => {
  "worklet";
  const phase = (((clock - k * CALL.dots.stagger) % CALL.dots.pulse) + CALL.dots.pulse) % CALL.dots.pulse;
  return CALL.dots.low + ((1 - CALL.dots.low) * (1 - Math.cos((2 * Math.PI * phase) / CALL.dots.pulse))) / 2;
};

/**
 * The End pill's three dots. While it listens they follow the microphone, and while Nexus speaks the words: the engine
 * sets `level` (`voice.ts`), each spoken word a pulse that fades. The level is smoothed with a 60 ms attack and a 220 ms
 * release, and moves only scale (up to 1.7) and opacity. Thinking is a 1.2 s pulse, each dot 0.2 s after the last.
 * Still and off hold at rest; off is grey. The frames run only during a call and never under Reduce Motion, where the
 * dots hold still and the state word and colour carry the state.
 */
export function CallDots({ mode, speaking, level, active, theme }: { mode: Mode; speaking: boolean; level: SharedValue<number>; active: boolean; theme: Theme }) {
  const reduce = useReducedMotion();
  const shownMode = useSharedValue<Mode>(mode);
  const decays = useSharedValue(speaking);
  const smooth = useSharedValue(0);
  const scales = [useSharedValue(1), useSharedValue(1), useSharedValue(1)];
  const opacities = [useSharedValue(1), useSharedValue(1), useSharedValue(1)];
  useEffect(() => {
    shownMode.set(mode);
    decays.set(speaking);
  }, [mode, speaking, shownMode, decays]);

  const frame = useFrameCallback((info) => {
    "worklet";
    const dt = Math.min(info.timeSincePreviousFrame ?? 16, 64);
    const now = shownMode.get();
    const target = now === "level" ? level.get() : 0;
    smooth.set(ease(smooth.get(), target, dt, target > smooth.get() ? CALL.dots.attack : CALL.dots.release));
    // A spoken word's pulse fades, so the dots follow the words and fall between them.
    if (decays.get()) level.set(fade(level.get(), dt));
    for (let k = 0; k < 3; k += 1) {
      const scale = now === "level" ? 1 + CALL.dots.grow * SHARE[k] * smooth.get() : 1;
      const opacity = now === "level" ? 0.45 + 0.55 * Math.min(1, smooth.get() * 1.4) : now === "pulse" ? pulse(info.timestamp, k) : 1;
      scales[k].set(ease(scales[k].get(), scale, dt, SETTLE));
      opacities[k].set(ease(opacities[k].get(), opacity, dt, SETTLE));
    }
  }, false);
  useEffect(() => {
    frame.setActive(active && !reduce);
    if (!active || reduce) {
      // At rest, for the next call and for Reduce Motion.
      smooth.set(0);
      [...scales, ...opacities].forEach((value) => value.set(1));
    }
    return () => frame.setActive(false);
  }, [active, reduce, frame]);

  const color = mode === "off" ? theme.tertiary : theme.working;
  return (
    <View style={styles.row} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Dot scale={scales[0]} opacity={opacities[0]} color={color} />
      <Dot scale={scales[1]} opacity={opacities[1]} color={color} />
      <Dot scale={scales[2]} opacity={opacities[2]} color={color} />
    </View>
  );
}

function Dot({ scale, opacity, color }: { scale: SharedValue<number>; opacity: SharedValue<number>; color: string }) {
  const style = useAnimatedStyle(() => ({ opacity: opacity.get(), transform: [{ scale: scale.get() }] }));
  return <Reanimated.View style={[styles.dot, { backgroundColor: color }, style]} />;
}

const styles = StyleSheet.create({
  row: { flexDirection: "row", alignItems: "center", gap: 3, height: 10 },
  dot: { width: 5, height: 5, borderRadius: 2.5 },
});
