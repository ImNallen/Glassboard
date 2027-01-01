import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createDither, threshold } from '../src/lib/dither.mjs';

const options = { width: 640, height: 400, pixel: 4, reach: .42, waveSize: 460, clear: [], room: 100 };
const dense = [77, 202, 160], sparse = [163, 233, 209];
function frame(overrides = {}, time = 20) {
  const dither = createDither({ ...options, ...overrides });
  const pixels = new Uint8ClampedArray(dither.columns * dither.rows * 4);
  dither.paint(pixels, time, dense, sparse);
  /** Average opacity of the cells in a region given in fractions of the canvas. */
  const cover = (left, top, right, bottom) => {
    let total = 0, count = 0;
    for (let row = Math.floor(top * dither.rows); row < bottom * dither.rows; row++) {
      for (let column = Math.floor(left * dither.columns); column < right * dither.columns; column++) { total += pixels[(row * dither.columns + column) * 4 + 3]; count++; }
    }
    return total / count / 255;
  };
  return { pixels, cover };
}

test('gives every cell of the 8 by 8 matrix its own threshold', () => {
  const limits = Array.from({ length: 64 }, (_, i) => threshold(i % 8, i >> 3));
  assert.equal(new Set(limits).size, 64);
  assert(limits.every(limit => limit > 0 && limit < 1));
});

test('rises from the bottom edge and leaves the top of the hero empty', () => {
  for (const time of [0, 20, 500, 3600]) {
    const { cover } = frame({}, time);
    assert.equal(cover(0, 0, 1, .4), 0);
    assert(cover(0, .9, 1, 1) > .3);
  }
});

test('keeps the area behind text empty', () => {
  const clear = [{ left: 256, right: 384, top: 320, bottom: 360 }];
  const region = [.4, .8, .6, .9];
  assert.equal(frame({ clear }).cover(...region), 0);
  assert(frame().cover(...region) > .15);
});

test('moves over time and repeats for the same moment', () => {
  assert.deepEqual(frame({}, 20).pixels, frame({}, 20).pixels);
  assert.notDeepEqual(frame({}, 20).pixels, frame({}, 22).pixels);
});
