// @ts-check
// Slow waves drawn as an ordered dither. The Figma design uses the same math as a shader fill
// ("Glassboard dither"); keep the two in step when changing the look. Only the clearing around
// text differs: here it follows the real words.

/** @typedef {{ left: number, top: number, right: number, bottom: number }} Box Text to stay clear of, in CSS pixels. */
/** @typedef {{ width: number, height: number, pixel: number, reach: number, waveSize: number, clear: Box[], room: number }} DitherOptions */
/** @typedef {readonly [number, number, number]} Rgb */

const DENSITY = .85, TALLEST_CREST = 1.3;

/** @param {number} x */
const fract = x => x - Math.floor(x);
/** @param {number} x */
const clamp = x => Math.min(1, Math.max(0, x));
/** @param {number} a @param {number} b @param {number} t */
const mix = (a, b, t) => a + (b - a) * t;
/** @param {number} from @param {number} to @param {number} x */
function smoothstep(from, to, x) {
  const t = clamp((x - from) / (to - from));
  return t * t * (3 - 2 * t);
}
/** @param {number} x @param {number} y */
function hash(x, y) {
  let a = fract(x * .1031), b = fract(y * .1031), c = a;
  const d = a * (b + 33.33) + b * (c + 33.33) + c * (a + 33.33);
  a += d; b += d; c += d;
  return fract((a + b) * c);
}
/** @param {number} x @param {number} y */
function noise(x, y) {
  const i = Math.floor(x), j = Math.floor(y), f = x - i, g = y - j;
  const u = f * f * (3 - 2 * f), v = g * g * (3 - 2 * g);
  return mix(mix(hash(i, j), hash(i + 1, j), u), mix(hash(i, j + 1), hash(i + 1, j + 1), u), v);
}
/** A cell's place in an 8 by 8 Bayer matrix, from 0 to 1. @param {number} column @param {number} row */
export function threshold(column, row) {
  let place = 0;
  for (let bit = 0; bit < 3; bit++) {
    const x = column >> bit & 1, y = row >> bit & 1;
    place = place * 4 + ((x ^ y) * 2 + y);
  }
  return (place + .5) / 64;
}
/** How deep a point sits under a drifting crest. @param {number} x @param {number} up @param {number} time @param {number} height @param {number} shift */
function wave(x, up, time, height, shift) {
  const swell = noise(x + shift + time * .06, shift + time * .05) * .75 + noise(x * 2.3 - time * .09 + shift, 7 + time * .07) * .25;
  return clamp((height * mix(.18, TALLEST_CREST, smoothstep(.22, .78, swell)) - up) / height);
}

/** @param {DitherOptions} options */
export function createDither({ width, height, pixel, reach, waveSize, clear, room }) {
  const columns = Math.ceil(width / pixel), rows = Math.ceil(height / pixel);
  // Nothing rises above the tallest crest, so those rows are never computed.
  const firstRow = Math.max(0, Math.floor(rows * (1 - reach * TALLEST_CREST)));
  const limits = Float32Array.from({ length: 64 }, (_, i) => threshold(i % 8, i >> 3));
  const allowed = new Float32Array(columns * rows);
  for (let row = firstRow; row < rows; row++) for (let column = 0; column < columns; column++) {
    const x = (column + .5) * pixel, y = (row + .5) * pixel;
    // Empty right around the words, then thickening to full strength `room` pixels away.
    const away = Math.min(room, ...clear.map(box => Math.hypot(Math.max(box.left - x, 0, x - box.right), Math.max(box.top - y, 0, y - box.bottom))));
    allowed[row * columns + column] = DENSITY * smoothstep(.1, 1, away / room);
  }
  return {
    columns, rows,
    /** Paint one frame of RGBA pixels, one per cell. @param {Uint8ClampedArray} pixels @param {number} time Seconds. @param {Rgb} dense @param {Rgb} sparse */
    paint(pixels, time, dense, sparse) {
      for (let row = firstRow; row < rows; row++) {
        const down = (row + .5) * pixel / height, up = 1 - down;
        for (let column = 0; column < columns; column++) {
          const cell = row * columns + column, x = (column + .5) * pixel / waveSize;
          const bend = noise(x * 1.4 + time * .05, down * 3 - time * .08) - .5;
          const density = allowed[cell] * (wave(x + bend * .7, up, time, reach, 3.1) * .62 + wave(x * 1.35 - bend * .5, up, -time * 1.3, reach * .6, 11.7) * .5);
          const limit = limits[(row % 8) * 8 + column % 8];
          // A soft step, so a cell fades in and out instead of blinking.
          const lit = smoothstep(limit - .008, limit + .03, density), ink = smoothstep(.15, .8, density), at = cell * 4;
          pixels[at] = mix(sparse[0], dense[0], ink);
          pixels[at + 1] = mix(sparse[1], dense[1], ink);
          pixels[at + 2] = mix(sparse[2], dense[2], ink);
          pixels[at + 3] = lit * 255;
        }
      }
    },
  };
}
