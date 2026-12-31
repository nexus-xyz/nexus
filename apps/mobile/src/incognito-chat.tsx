import { useEffect, type ReactNode } from "react";
import { Platform, Pressable, StyleSheet, Text, View, useWindowDimensions } from "react-native";
import Reanimated, { ReduceMotion, useAnimatedStyle, useSharedValue, withDelay, withTiming } from "react-native-reanimated";
import Svg, { Circle, Path } from "react-native-svg";
import { Glass, useGlass } from "@/glass";
import { haptic } from "@/haptics";
import { CALL, INCOGNITO, SCALE } from "@/motion";
import { Sheet, SheetRow } from "@/sheet";
import { font, text, useTheme } from "@/theme";

/**
 * An incognito chat's parts (the design's P1–P3 and M2): the toggle at the top right of an empty chat, the darker
 * ground that spreads from it, the header pill, the hero with its three facts, the composer's dashed edge, the footnote
 * and the sheet that asks before an incognito chat with messages is deleted. Each part plays its own step of
 * `INCOGNITO`, so the whole turns around from where it is when the toggle is pressed again mid-way.
 */

type Step = { at: number; run: number };
type Part = { in: Step; out: Step };

/**
 * How far one part has arrived, 0 to 1, as the toggle moves: in on `INCOGNITO.arrive`, out on an ease-in. `invert`:
 * a part that leaves when incognito turns on (the greeting).
 */
function useStep(on: boolean, part: Part, invert = false) {
  const value = useSharedValue(on !== invert ? 1 : 0);
  useEffect(() => {
    const target = on !== invert ? 1 : 0;
    const step = on ? part.in : part.out;
    const easing = target ? INCOGNITO.arrive : CALL.quiet;
    value.value = withDelay(step.at, withTiming(target, { duration: step.run, easing, reduceMotion: ReduceMotion.System }), ReduceMotion.System);
    // `part` is a constant of `INCOGNITO`, or a stagger of one.
  }, [on]);
  return value;
}

/** An arrival that fades in and settles `rise` points down into place. */
function useArrive(on: boolean, part: Part, rise = 0, from = 1) {
  const value = useStep(on, part);
  return useAnimatedStyle(() => ({
    opacity: value.value,
    transform: [{ translateY: (value.value - 1) * rise }, { scale: from + (1 - from) * value.value }],
  }));
}

/**
 * The darker ground: a circle that spreads from the toggle's centre (`x`, `y` on the screen) to the farthest corner,
 * and closes back into it, faster. It sits under the messages and never takes a touch.
 */
export function IncognitoGround({ on, x, y }: { on: boolean; x: number; y: number }) {
  const theme = useTheme();
  const { width, height } = useWindowDimensions();
  const radius = Math.hypot(Math.max(x, width - x), Math.max(y, height - y));
  const spread = useSharedValue(on ? 1 : 0);
  useEffect(() => {
    spread.value = withTiming(on ? 1 : 0, {
      duration: on ? INCOGNITO.wipe.in : INCOGNITO.wipe.out,
      easing: on ? INCOGNITO.arrive : INCOGNITO.close,
      reduceMotion: ReduceMotion.System,
    });
  }, [on, spread]);
  const circle = useAnimatedStyle(() => ({ transform: [{ scale: spread.value }] }));
  return (
    <View pointerEvents="none" style={styles.ground} accessibilityElementsHidden importantForAccessibility="no-hide-descendants">
      <Reanimated.View
        style={[{ left: x - radius, top: y - radius, width: radius * 2, height: radius * 2, borderRadius: radius, backgroundColor: theme.incognito }, styles.circle, circle]}
      />
    </View>
  );
}

/** The toggle: a switch for VoiceOver and TalkBack, filled while on. */
export function IncognitoButton({ on, onToggle }: { on: boolean; onToggle: () => void }) {
  const theme = useTheme();
  const glass = useGlass();
  const fill = useArrive(on, INCOGNITO.button);
  return (
    <Pressable
      onPress={() => {
        haptic("tap");
        onToggle();
      }}
      accessibilityRole="switch"
      accessibilityState={{ checked: on }}
      accessibilityLabel="Incognito chat"
      accessibilityHint={on ? undefined : "This chat will not be saved"}
      hitSlop={6}
      android_ripple={Platform.OS === "android" ? { color: theme.ripple, borderless: true, radius: 22 } : undefined}
      style={({ pressed }) => pressed && !glass && Platform.OS !== "android" && styles.pressed}
      testID="incognito-toggle"
    >
      <Glass interactive style={styles.round}>
        <Reanimated.View style={[styles.roundFill, { backgroundColor: theme.fill, borderColor: theme.outline }, fill]} />
        <Glyph size={20} color={theme.foreground} />
      </Glass>
    </Pressable>
  );
}

/** The header's title, with the Incognito pill dropping in over it. */
export function IncognitoTitle({ on, children }: { on: boolean; children?: ReactNode }) {
  const pill = useStep(on, INCOGNITO.pill);
  const title = useAnimatedStyle(() => ({ opacity: 1 - pill.value }));
  return (
    <View style={styles.titleSlot}>
      {children ? (
        <Reanimated.View style={title} accessibilityElementsHidden={on} importantForAccessibility={on ? "no-hide-descendants" : "auto"}>
          {children}
        </Reanimated.View>
      ) : null}
      <View style={children ? styles.over : undefined} pointerEvents="none">
        <IncognitoPill on={on} />
      </View>
    </View>
  );
}

function IncognitoPill({ on }: { on: boolean }) {
  const theme = useTheme();
  const drop = useArrive(on, INCOGNITO.pill, INCOGNITO.pill.rise, SCALE.press);
  return (
    <Reanimated.View
      style={[styles.pill, { backgroundColor: theme.fill }, drop]}
      accessible={on}
      accessibilityRole="header"
      accessibilityLabel="Incognito chat"
      accessibilityElementsHidden={!on}
      importantForAccessibility={on ? "yes" : "no-hide-descendants"}
    >
      <Glyph size={14} color={theme.foreground} />
      <Text style={[styles.pillText, { color: theme.foreground }]}>Incognito</Text>
    </Reanimated.View>
  );
}

/**
 * The empty chat's middle: the greeting (`children`) and the incognito hero share one place, so nothing moves while
 * one leaves and the other arrives.
 */
export function IncognitoStage({ on, children }: { on: boolean; children: ReactNode }) {
  const shown = useStep(on, INCOGNITO.greeting, true);
  const greeting = useAnimatedStyle(() => ({ opacity: shown.value, transform: [{ translateY: (shown.value - 1) * INCOGNITO.greeting.rise }] }));
  return (
    <View style={styles.stage}>
      <Reanimated.View
        style={[styles.stage, greeting]}
        pointerEvents={on ? "none" : "box-none"}
        accessibilityElementsHidden={on}
        importantForAccessibility={on ? "no-hide-descendants" : "auto"}
      >
        {children}
      </Reanimated.View>
      <View style={styles.heroSlot} pointerEvents="none" accessibilityElementsHidden={!on} importantForAccessibility={on ? "auto" : "no-hide-descendants"}>
        <IncognitoHero on={on} />
      </View>
    </View>
  );
}

const FACTS = [
  { label: "Not saved to your chats", paths: ["M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4", "M12 8v4l2.5 2.5", "M3 21 21 3"] },
  { label: "No memory used or saved", paths: ["M9 4.5a3 3 0 0 0-3 3 3 3 0 0 0-2 5 3 3 0 0 0 2 5 3 3 0 0 0 6 1.5V6a1.5 1.5 0 0 0-3-1.5zM15 4.5a3 3 0 0 1 3 3 3 3 0 0 1 2 5 3 3 0 0 1-2 5 3 3 0 0 1-6 1.5", "M3 21 21 3"] },
  { label: "Zero-retention models only", paths: ["M12 3 5 6v5.5c0 4.4 3 8 7 9.5 4-1.5 7-5.1 7-9.5V6z", "m9 12 2 2 4-4"] },
] as const;

/** The glyph in its dashed ring (its hat, then its glasses), "Incognito chat", and what that means. */
function IncognitoHero({ on }: { on: boolean }) {
  const theme = useTheme();
  const ring = useArrive(on, INCOGNITO.glyph, 0, 0.9);
  const hat = useArrive(on, INCOGNITO.hat, INCOGNITO.hat.rise);
  const glasses = useArrive(on, INCOGNITO.glasses, INCOGNITO.glasses.rise);
  const title = useArrive(on, INCOGNITO.title, -INCOGNITO.title.rise);
  return (
    <View style={styles.hero}>
      <Reanimated.View style={[styles.glyph, { borderColor: theme.outline }, ring]}>
        <Reanimated.View style={[styles.glyphLayer, hat]}>
          <Svg width={26} height={26} viewBox="0 0 24 24" fill="none" stroke={theme.foreground} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round">
            <Path d={HAT} />
          </Svg>
        </Reanimated.View>
        <Reanimated.View style={[styles.glyphLayer, glasses]}>
          <Svg width={26} height={26} viewBox="0 0 24 24" fill="none" stroke={theme.foreground} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round">
            <Glasses />
          </Svg>
        </Reanimated.View>
      </Reanimated.View>
      <Reanimated.Text style={[styles.heroTitle, { color: theme.foreground }, title]} accessibilityRole="header">
        Incognito chat
      </Reanimated.Text>
      <View style={styles.facts}>
        {FACTS.map((fact, index) => <Fact key={fact.label} on={on} index={index} label={fact.label} paths={fact.paths} />)}
      </View>
    </View>
  );
}

function Fact({ on, index, label, paths }: { on: boolean; index: number; label: string; paths: readonly string[] }) {
  const theme = useTheme();
  const { facts } = INCOGNITO;
  const arrive = useArrive(on, { in: { at: facts.in.at + index * facts.stagger, run: facts.in.run }, out: facts.out }, -facts.rise);
  return (
    <Reanimated.View style={[styles.fact, arrive]}>
      <Svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke={theme.muted} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round">
        {paths.map((d) => <Path key={d} d={d} />)}
      </Svg>
      <Text style={[styles.factText, { color: theme.muted }]}>{label}</Text>
    </Reanimated.View>
  );
}

/** The composer's dashed edge, over its pill: `box` when the composer is a box (from two lines). */
export function IncognitoEdge({ on, box }: { on: boolean; box: boolean }) {
  const theme = useTheme();
  const edge = useArrive(on, INCOGNITO.edge);
  return <Reanimated.View pointerEvents="none" style={[styles.edge, box && styles.edgeBox, { borderColor: theme.outline }, edge]} />;
}

/** The line under the composer, last to arrive. */
export function IncognitoNote({ on }: { on: boolean }) {
  const theme = useTheme();
  const note = useArrive(on, INCOGNITO.note);
  return (
    <Reanimated.Text style={[styles.note, { color: theme.tertiary }, note]} accessibilityElementsHidden={!on} importantForAccessibility={on ? "auto" : "no-hide-descendants"}>
      Deleted when you leave it.
    </Reanimated.Text>
  );
}

/** Asked before an incognito chat with messages goes (P3): Gateway kept no copy. */
export function LeaveIncognitoSheet({ visible, onLeave, onStay }: { visible: boolean; onLeave: () => void; onStay: () => void }) {
  const theme = useTheme();
  return (
    <Sheet visible={visible} onClose={onStay}>
      <View style={styles.sheetHead}>
        <Text style={[styles.sheetTitle, { color: theme.foreground }]} accessibilityRole="header">Delete this incognito chat?</Text>
        <Text style={[styles.sheetBody, { color: theme.muted }]}>Nexus keeps no copy, so you can't open it again.</Text>
      </View>
      <SheetRow label="Delete and leave" tone="primary" onPress={onLeave} />
      <SheetRow label="Keep chatting" onPress={onStay} />
    </Sheet>
  );
}

const HAT = "M3 11h18M5.5 11 7.6 5.2a1 1 0 0 1 .95-.7h6.9a1 1 0 0 1 .95.7L18.5 11";

function Glasses() {
  return (
    <>
      <Circle cx={7.5} cy={16} r={2.8} />
      <Circle cx={16.5} cy={16} r={2.8} />
      <Path d="M10.3 16h3.4" />
    </>
  );
}

/** The incognito mark: a hat over glasses. */
function Glyph({ size, color }: { size: number; color: string }) {
  return (
    <Svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke={color} strokeWidth={1.6} strokeLinecap="round" strokeLinejoin="round">
      <Path d={HAT} />
      <Glasses />
    </Svg>
  );
}

const FILL = { position: "absolute", top: 0, right: 0, bottom: 0, left: 0 } as const;
const styles = StyleSheet.create({
  ground: { ...FILL, overflow: "hidden" },
  circle: { position: "absolute" },
  round: { width: 44, height: 44, borderRadius: 22, alignItems: "center", justifyContent: "center", overflow: "hidden" },
  roundFill: { ...FILL, borderRadius: 22, borderWidth: StyleSheet.hairlineWidth },
  pressed: { transform: [{ scale: SCALE.press }] },
  titleSlot: { alignItems: "center", justifyContent: "center" },
  over: { ...FILL, alignItems: "center", justifyContent: "center" },
  pill: { flexDirection: "row", alignItems: "center", gap: 6, height: 28, paddingHorizontal: 12, borderRadius: 14 },
  pillText: { ...text.xs, fontFamily: font.medium },
  stage: { flex: 1 },
  heroSlot: { ...FILL, justifyContent: "center", alignItems: "center", paddingHorizontal: 32 },
  hero: { alignItems: "center", gap: 16 },
  glyph: { width: 56, height: 56, borderRadius: 28, borderWidth: 1, borderStyle: "dashed", alignItems: "center", justifyContent: "center" },
  glyphLayer: { position: "absolute" },
  heroTitle: { ...text.xl, fontFamily: font.display, textAlign: "center" },
  facts: { gap: 8, alignItems: "flex-start" },
  fact: { flexDirection: "row", alignItems: "center", gap: 8 },
  factText: { ...text.xs, fontFamily: font.regular },
  edge: { ...FILL, borderRadius: 28, borderWidth: 1, borderStyle: "dashed" },
  edgeBox: { borderRadius: 20 },
  note: { ...text.xs, fontFamily: font.regular, textAlign: "center" },
  sheetHead: { gap: 6, paddingHorizontal: Platform.OS === "android" ? 24 : 20, paddingTop: 12, paddingBottom: 8 },
  sheetTitle: { ...text.body, fontFamily: font.medium },
  sheetBody: { ...text.sm, fontFamily: font.regular },
});
