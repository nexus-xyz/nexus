import { useEffect } from "react";
import { StyleSheet, useColorScheme, useWindowDimensions } from "react-native";
import Reanimated, { cancelAnimation, useAnimatedStyle, useReducedMotion, useSharedValue, withRepeat, withSequence, withTiming, type SharedValue } from "react-native-reanimated";
import Svg, { Defs, RadialGradient, Rect, Stop } from "react-native-svg";
import { DURATION, EASE, GLOW, timing } from "@/motion";
import { useTheme } from "@/theme";

/**
 * A new chat's glow: ice light that rises from under the composer when the screen opens, then drifts slowly behind
 * the empty screen, so the home looks awake. It is three soft pools of light: a wide base under the composer, and two
 * pools that drift across each other. It fades out when the first message goes. `active` is false while another screen
 * covers this one, and the drift pauses then. It never takes a touch, and VoiceOver skips it.
 */
export function HomeGlow({ visible, active }: { visible: boolean; active: boolean }) {
  const theme = useTheme();
  const dark = useColorScheme() === "dark";
  const { width } = useWindowDimensions();
  const reduce = useReducedMotion();
  const shown = useSharedValue(0);
  const lift = useSharedValue(reduce ? 0 : GLOW.rise);
  const breath = useSharedValue(0);
  const left = useSharedValue(0);
  const right = useSharedValue(0);
  const moving = visible && active && !reduce;

  useEffect(() => {
    if (!visible) {
      shown.value = withTiming(0, timing(DURATION.base));
      return;
    }
    if (reduce) {
      shown.value = withTiming(GLOW.rest, timing(DURATION.fast));
      return;
    }
    shown.value = withSequence(withTiming(1, { duration: GLOW.bloom, easing: EASE }), withTiming(GLOW.rest, { duration: GLOW.settle, easing: GLOW.easing }));
    lift.value = withTiming(0, { duration: GLOW.bloom, easing: EASE });
  }, [visible, reduce, shown, lift]);

  useEffect(() => {
    if (!moving) return;
    loop(breath, GLOW.breathe);
    loop(left, GLOW.drift[0]);
    loop(right, GLOW.drift[1]);
    return () => [breath, left, right].forEach((value) => cancelAnimation(value));
  }, [moving, breath, left, right]);

  const whole = useAnimatedStyle(() => ({ opacity: shown.value, transform: [{ translateY: lift.value }] }));
  const base = useAnimatedStyle(() => ({ transform: [{ scale: 1 + (GLOW.grow - 1) * breath.value }] }));
  const leftDrift = useAnimatedStyle(() => ({ transform: [{ translateX: left.value * width * 0.35 }, { translateY: -left.value * width * 0.1 }] }));
  const rightDrift = useAnimatedStyle(() => ({ transform: [{ translateX: -right.value * width * 0.3 }, { translateY: right.value * width * 0.06 }] }));

  // How strong each pool is at its center: ice reads stronger on the light screen, so light mode uses less of it.
  const strength = dark ? { base: 0.42, left: 0.28, right: 0.24 } : { base: 0.26, left: 0.16, right: 0.14 };
  return (
    <Reanimated.View pointerEvents="none" style={[StyleSheet.absoluteFill, styles.clip, whole]} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Pool id="glow-base" color={theme.ice} strength={strength.base} style={[{ width: width * 1.6, height: width, left: -width * 0.3, bottom: -width * 0.42 }, base]} />
      <Pool id="glow-left" color={theme.ice} strength={strength.left} style={[{ width: width * 1.1, height: width * 1.1, left: -width * 0.45, bottom: 0 }, leftDrift]} />
      <Pool id="glow-right" color={theme.working} strength={strength.right} style={[{ width: width * 0.95, height: width * 0.95, left: width * 0.45, bottom: width * 0.18 }, rightDrift]} />
    </Reanimated.View>
  );
}

/**
 * Takes `value` from where it is to 1 and back to 0, again and again, `period` ms a round. It starts from where it
 * is, so a drift that paused picks up from there.
 */
function loop(value: SharedValue<number>, period: number) {
  const half = { duration: period / 2, easing: GLOW.easing };
  value.value = withRepeat(withSequence(withTiming(1, half), withTiming(0, half)), -1);
}

/** One pool of light: `color` at `strength` in its middle, fading to nothing at its edge. */
function Pool({ id, color, strength, style }: { id: string; color: string; strength: number; style: React.ComponentProps<typeof Reanimated.View>["style"] }) {
  return (
    <Reanimated.View style={[styles.pool, style]}>
      <Svg width="100%" height="100%">
        <Defs>
          <RadialGradient id={id} cx="50%" cy="50%" r="50%">
            <Stop offset="0" stopColor={color} stopOpacity={strength} />
            <Stop offset="0.45" stopColor={color} stopOpacity={strength * 0.45} />
            <Stop offset="1" stopColor={color} stopOpacity={0} />
          </RadialGradient>
        </Defs>
        <Rect width="100%" height="100%" fill={`url(#${id})`} />
      </Svg>
    </Reanimated.View>
  );
}

const styles = StyleSheet.create({
  clip: { overflow: "hidden" },
  pool: { position: "absolute" },
});
