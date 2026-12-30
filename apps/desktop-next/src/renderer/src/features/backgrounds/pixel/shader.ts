// The one shader of a pixel scene (scene.ts). It draws at the canvas's own size: the art covers the canvas, anchored
// low so the land stays in view; art pixels stay square blocks (the art is Scale2x'd once, then sampled nearest). The
// sky is the theme's gradient. Clouds slide as one rigid layer by fractions of a pixel: a screen pixel that a block's
// edge crosses mixes the two sides by how much of it each covers, so the motion is smooth and no block changes width.
// Grass sways by whole art pixels, in the wind and where the pointer has just been. A dusk tint taken from the sky lies
// over the land.
import { MARKS } from './pointer'

/** Art pixels to one pixel of the texture: the art is Scale2x'd before it is drawn. */
export const K = 2
/** The room around the art: the canvas covers a little more than the art, and the field goes on mirrored past it. */
const ROOM = 1.08

export const VERTEX = `
attribute vec2 p;
void main() { gl_Position = vec4(p, 0., 1.); }
`

export const FRAGMENT = `
precision mediump float;
uniform sampler2D art;
uniform sampler2D mask;
uniform vec2 size;
uniform vec2 screen;
uniform float t;
uniform float horizon;
uniform float clouds;
uniform float wind;
uniform vec3 skyc[6];
uniform float skyn;
// Where the pointer has just been (pointer.ts): each mark (x, y) in canvas pixels from the top left, z how far the
// grass there leans right now (signed: the way the pointer went), 0 for no mark.
uniform vec4 trail[${MARKS}];
const vec2 ANCHOR = vec2(.5, .7);
const float K = ${K}.;

vec4 at(vec2 px) { return texture2D(art, (px + .5) / size); }
vec4 what(vec2 px) { return texture2D(mask, (px + .5) / size); }
float lum(vec3 c) { return dot(c, vec3(.299, .587, .114)); }
float fold(float x) { return x < 0. ? -x - 1. : (x >= size.x ? 2. * size.x - 1. - x : x); }
// A colour as a tint: its hue at full brightness.
vec3 tintOf(vec3 c) { return c / max(max(c.r, c.g), max(max(c.b, .001), .001)); }

// The sky at a height over the art (0 its top, horizon where the land starts): the theme's colours, evenly spaced,
// darker past the art's top.
vec3 sky(float y) {
  float f = clamp(y / horizon, 0., 1.) * (skyn - 1.);
  vec3 c = skyc[0];
  for (int i = 1; i < 6; i++) {
    if (float(i) < skyn) c = mix(c, skyc[i], smoothstep(0., 1., clamp(f - float(i - 1), 0., 1.)));
  }
  return mix(skyc[0] * .45, c, smoothstep(-.38, 0., y));
}

vec3 last() {
  vec3 c = skyc[0];
  for (int i = 1; i < 6; i++) { if (float(i) < skyn) c = skyc[i]; }
  return c;
}

// The cloud at an art cell of the moving layer, or what is behind when there is none. Past the art's edge the clouds
// come back mirrored, so the loop has no seam.
vec3 cloud(vec2 c, vec3 behind, vec3 glow) {
  float sx = mod(c.x, size.x * 2.);
  vec2 from = vec2(sx < size.x ? sx : size.x * 2. - 1. - sx, c.y);
  if (from.y < 0.) return behind;
  vec4 fm = what(from);
  if (fm.g < .5 || fm.r < .5) return behind;
  return at(from).rgb + glow * .25;
}

void main() {
  vec2 world = size * ${ROOM};
  vec2 off = vec2((world.x - size.x) * .5, world.y - size.y);
  vec2 frag = vec2(gl_FragCoord.x, screen.y - gl_FragCoord.y);
  float scale = max(screen.x / world.x, screen.y / world.y);
  vec2 w = (frag - screen * ANCHOR) / scale + world * ANCHOR;
  vec2 a = w - off;
  vec2 px = vec2(fold(floor(a.x)), floor(a.y));
  float y = a.y / size.y;
  vec3 warm = tintOf(last());
  vec2 sun = vec2(.6, horizon - .03);
  vec3 glow = warm * exp(-length((a / size - sun) * vec2(1.6, 2.6)) * 3.);
  vec3 col;

  vec4 m = px.y < 0. ? vec4(1., 0., 0., 1.) : what(px);
  if (m.r > .5) {
    col = sky(y) + glow * .45;
    float cx = (frag.x + t * clouds * K * scale - screen.x * ANCHOR.x) / scale + world.x * ANCHOR.x - off.x;
    float cy = floor(a.y);
    float hw = .5 / scale;
    float left = floor(cx - hw), right = floor(cx + hw);
    vec3 here = cloud(vec2(left, cy), col, glow);
    col = left == right ? here : mix(here, cloud(vec2(right, cy), col, glow), clamp((cx + hw - right) * scale, 0., 1.));
  } else {
    vec3 base = at(px).rgb;
    float kind = m.b;
    // Wind: grass moves by whole art pixels, more near the front; gusts sweep across from the left.
    float front = clamp((px.y - horizon * size.y) / ((1. - horizon) * size.y), 0., 1.);
    float gust = smoothstep(.35, 1., sin(t * .45 - px.x * .025 / K) * .5 + .5);
    float wave = sin(t * 2.2 - px.x * .09 / K + px.y * .06 / K);
    float reach = (kind > .9 ? mix(.6, 2.2, front) : (kind > .4 ? .9 : 0.)) * K * wind;
    // The pointer walks through the grass: each mark leans the grass around it the way the pointer went, on the mark's
    // own clock, so a wake follows the pointer. Near the foot of the window a mark reaches wide and bends far; towards
    // the horizon it is small and flat. Nothing is pushed apart, so there is no lens. Bushes and trees give a little.
    float give = kind > .9 ? 1. : (kind > .4 ? .3 : 0.);
    float bend = 0.;
    if (give > 0.) {
      for (int i = 0; i < ${MARKS}; i++) {
        vec4 mk = trail[i];
        if (mk.z == 0.) continue;
        vec2 mp = (mk.xy - screen * ANCHOR) / scale + world * ANCHOR - off;
        float depth = clamp((mp.y - horizon * size.y) / ((1. - horizon) * size.y), 0., 1.);
        float r = mix(6., 20., depth) * K;
        vec2 d = (a - mp) * vec2(1., mix(3.2, 1.8, depth));
        float near = 1. - smoothstep(0., r, length(d));
        bend += mk.z * near * near;
      }
      bend *= -mix(.5, 3.6, front) * give * K;
    }
    float shift = floor(wave * reach * gust + bend + .5);
    if (shift != 0.) {
      vec2 from = vec2(fold(px.x + shift), px.y);
      if (abs(what(from).b - kind) < .05) base = at(from).rgb;
    }
    if (kind > .9) base *= 1. + .10 * wind * smoothstep(.6, 1., wave) * gust;
    col = base;
    // Mountains and far hills take the haze of the sky's middle.
    if (kind > .2 && kind < .3) col = mix(col, lum(col) * tintOf(sky(horizon * .5)) + .04, .55);
    // Dusk over the land: the horizon's colour near it, the top of the sky's towards the foot.
    vec3 tint = mix(warm, tintOf(skyc[0]), smoothstep(horizon - .04, 1., y));
    col *= mix(vec3(1.), tint, .45);
    col += glow * .22;
  }
  gl_FragColor = vec4(col, 1.);
}
`

/** `#rrggbb` as the shader's colour. */
export const rgb = (hex: string): [number, number, number] => [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16) / 255) as [number, number, number]
