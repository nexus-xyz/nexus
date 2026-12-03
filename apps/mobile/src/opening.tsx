import { useEffect, useState } from "react";
import { StyleSheet, View } from "react-native";
import Reanimated, {
  Easing,
  useAnimatedProps,
  useAnimatedStyle,
  useReducedMotion,
  useSharedValue,
  withDelay,
  withTiming,
  type SharedValue,
} from "react-native-reanimated";
import Svg, { Path } from "react-native-svg";
import { whenRevealed } from "@/app-reveal";
import { MARK_LAYERS, MARK_VIEWBOX } from "@/nexus-mark-paths";
import { OPENING } from "@/motion";
import { cubicBezier, layerLight, stage } from "@/opening-motion";
import { useTheme } from "@/theme";

const AnimatedPath = Reanimated.createAnimatedComponent(Path);

/** Whether this launch's opening has played to its end: it plays once a launch. */
let opened = false;

/** The opening's clock, in ms from its first frame (`OPENING`), and whether it plays. */
export interface Opening {
  clock: SharedValue<number>;
  playing: boolean;
}

/**
 * The app's opening, once a launch, on a new chat (`eligible`). It starts once the splash screen has gone
 * (`app-reveal.ts`), and counts as played only at its end: the home mounts again as the account loads, and the one
 * that shows plays it. Later new chats, and Reduce Motion, start at its end, so everything is in place at once.
 * Whether the screen is in front is not asked: on the first render the navigator can still say it is not, and a home
 * under a screen a link opened plays its 1.6 s unseen.
 */
export function useOpening(eligible: boolean): Opening {
  const reduce = useReducedMotion();
  const [playing] = useState(() => eligible && !reduce && !opened);  const clock = useSharedValue(playing ? 0 : OPENING.total);
  useEffect(() => {
    if (!playing) return;
    let ended: ReturnType<typeof setTimeout> | undefined;
    const stop = whenRevealed(() => {      clock.value = withDelay(OPENING.afterSplash, withTiming(OPENING.total, { duration: OPENING.total, easing: Easing.linear }));
      ended = setTimeout(() => {
        opened = true;
      }, OPENING.afterSplash + OPENING.total);
    });
    return () => {
      stop();
      clearTimeout(ended);
    };
  }, [playing, clock]);
  return { clock, playing };
}

/**
 * The greeting's Nexus mark, `size` points across, as it assembles in the opening: `OPENING.scale` times its size and
 * `lift` points under its place, its layers lighting from the core out while it turns forward a sixth and settles,
 * then gliding into place. It is drawn at the large size and shrunk to rest, so it stays sharp at both. At the
 * opening's end it is the plain mark. It only decorates.
 */
export function OpeningMark({ opening, size, lift }: { opening: Opening; size: number; lift: number }) {
  const theme = useTheme();
  const big = size * OPENING.scale;
  const { clock } = opening;
  const motion = useAnimatedStyle(() => {
    const t = clock.value;
    const turn = OPENING.turnFrom * (1 - cubicBezier(0, 0, 0.2, 1, stage(t, 0, OPENING.turn)));
    const glide = cubicBezier(0.2, 0.7, 0.2, 1, stage(t, OPENING.glideAt, OPENING.glideAt + OPENING.glide));
    const scale = (1 + (OPENING.scale - 1) * (1 - glide)) / OPENING.scale;
    return { transform: [{ translateY: lift * (1 - glide) }, { scale }, { rotate: `${turn}deg` }] };
  });
  return (
    <View style={{ width: size, height: size }} accessibilityElementsHidden importantForAccessibility="no-hide-descendants" pointerEvents="none">
      <Reanimated.View style={[styles.mark, { width: big, height: big, left: (size - big) / 2, top: (size - big) / 2 }, motion]}>
        <Svg width={big} height={big} viewBox={MARK_VIEWBOX}>
          {MARK_LAYERS.map((layer, index) => (
            <Layer key={index} d={layer.d} width={layer.width} index={index} clock={clock} ink={theme.foreground} />
          ))}
        </Svg>
      </Reanimated.View>
    </View>
  );
}

function Layer({ d, width, index, clock, ink }: { d: string; width: number; index: number; clock: SharedValue<number>; ink: string }) {
  const props = useAnimatedProps(() => ({
    strokeOpacity: layerLight(index, MARK_LAYERS.length, clock.value, OPENING.layerStagger, OPENING.layerRise),
  }));
  return <AnimatedPath d={d} animatedProps={props} fill="none" stroke={ink} strokeWidth={width} strokeLinejoin="round" />;
}

/**
 * What arrives in the opening, from `at` ms over `duration`: it rises `rise` points into place as it fades in, on the
 * brand's curve. Before the opening's clock reaches it, it is not there; after, it stays.
 */
export function useArrival(opening: Opening, at: number, duration: number, rise: number) {
  const { clock } = opening;
  return useAnimatedStyle(() => {
    const p = cubicBezier(0.2, 0.7, 0.2, 1, stage(clock.value, at, at + duration));
    return { opacity: p, transform: [{ translateY: rise * (1 - p) }] };
  });
}

const styles = StyleSheet.create({
  mark: { position: "absolute" },
});
