import { useEffect } from "react";
import { StyleSheet, useColorScheme, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useReanimatedKeyboardAnimation } from "react-native-keyboard-controller";
import Reanimated, { interpolate, interpolateColor, useAnimatedStyle, useSharedValue, withTiming } from "react-native-reanimated";
import { Glass } from "@/glass";
import { DURATION, timing } from "@/motion";
import { useScreenOwnsKeyboard } from "@/screen-keyboard";
import { EdgeFade } from "@/top-bar";
import type { Theme } from "@/theme";

/**
 * The floating composer: Liquid Glass on iOS 26 (`glass.tsx` has the stand-ins), over a fade of the screen, in the
 * desktop's frame. `footer` sits under the pill, above the home indicator
 * (the Assistant's line). `edge` lies over the pill's edge (an incognito chat's dashed one), and `note` is a line in
 * the room under the pill while the keyboard is down. `fade`: the ground the screen fades to, when not the screen's.
 */
export function Composer({ theme, focused, box, footer, edge, note, fade, children }: {
  theme: Theme;
  focused: boolean;
  box: boolean;
  footer?: React.ReactNode;
  edge?: React.ReactNode;
  note?: React.ReactNode;
  fade?: string;
  children: React.ReactNode;
}) {
  const insets = useSafeAreaInsets();
  // The home indicator's inset below the pill while the keyboard is down, 8 pt above it while up, eased with the
  // keyboard's own progress on the UI thread rather than switched when it starts to move. The sidebar's keyboard leaves it.
  const { progress } = useReanimatedKeyboardAnimation();
  const owns = useScreenOwnsKeyboard();
  // A note needs a caption's room under the pill, even on a phone with no home indicator.
  const closed = Math.max(insets.bottom, note ? 28 : 12);
  const bottom = useAnimatedStyle(() => ({ paddingBottom: owns ? interpolate(progress.value, [0, 1], [closed, 8]) : closed }));
  const noteShown = useAnimatedStyle(() => ({ height: closed, opacity: owns ? 1 - progress.value : 1 }));
  return (
    <Reanimated.View style={[styles.composer, bottom]}>
      <EdgeFade color={fade ?? theme.screen} edge="bottom" style={[StyleSheet.absoluteFill, { top: -20 }]} />
      <View>
        <Glass style={[styles.pill, box && styles.box]}>{children}</Glass>
        <ComposerRing focused={focused} box={box} />
        {edge}
      </View>
      {footer}
      {note ? <Reanimated.View pointerEvents="none" style={[styles.note, noteShown]}>{note}</Reanimated.View> : null}
    </Reanimated.View>
  );
}

/**
 * The desktop's composer frame: a hairline ring in the ink at 6 % and a soft shadow, a 1 pt drop and a 6 pt one; with
 * the focus the ring turns to the ink at 20 % over 180 ms. No hue and no glow: the Send and Stop button and the
 * transcript say what the chat does, and the box stays neutral. A layer over the pill's edge that never takes a touch,
 * the pill's sibling, so the glass under it renders.
 */
function ComposerRing({ focused, box }: { focused: boolean; box: boolean }) {
  const dark = useColorScheme() === "dark";
  const ink = dark ? "255,255,255" : "0,0,0";
  const focus = useSharedValue(focused ? 1 : 0);
  useEffect(() => {
    focus.value = withTiming(focused ? 1 : 0, timing(DURATION.fast));
  }, [focused, focus]);
  const ring = useAnimatedStyle(() => ({
    borderColor: interpolateColor(focus.value, [0, 1], [`rgba(${ink},0.06)`, `rgba(${ink},0.2)`]),
  }));
  const [near, far] = dark ? [0.15, 0.18] : [0.05, 0.06];
  const shadow = `0 1px 2px rgba(0,0,0,${near}), 0 6px 16px rgba(0,0,0,${far})`;
  return <Reanimated.View pointerEvents="none" style={[styles.ring, box && styles.box, { boxShadow: shadow }, ring]} />;
}

const styles = StyleSheet.create({
  composer: { paddingHorizontal: 12, paddingTop: 6 },
  pill: { borderRadius: 28, borderCurve: "continuous", paddingHorizontal: 6, paddingTop: 4, paddingBottom: 6 },
  ring: { position: "absolute", top: 0, right: 0, bottom: 0, left: 0, borderRadius: 28, borderCurve: "continuous", borderWidth: 1 },
  box: { borderRadius: 20 },
  note: { position: "absolute", left: 12, right: 12, bottom: 0, paddingTop: 4 },
});
