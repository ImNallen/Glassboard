import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createStepper } from '../src/lib/window-scroll.mjs';

/** Feed wheel deltas `gap` ms apart and collect the steps they make. */
function steps(deltas, { gap = 16, start = 1000, step = createStepper() } = {}) {
  return deltas.map((delta, i) => step(delta, start + i * gap)).filter(Boolean);
}

test('one notch of a wheel is one step, either way', () => {
  assert.deepEqual(steps([100]), [1]);
  assert.deepEqual(steps([-100]), [-1]);
  assert.deepEqual(steps([100, 100, -100], { gap: 900 }), [1, 1, -1]);
});

test('a swipe and the long fade after it is one step', () => {
  const swipe = [2, 9, 30, 70, 110, ...Array.from({ length: 90 }, (_, i) => Math.max(1, Math.round(120 * .95 ** i)))];
  assert.deepEqual(steps(swipe), [1]);
});

test('a second swipe during the fade of the first is a second step', () => {
  const fade = Array.from({ length: 60 }, (_, i) => Math.max(1, Math.round(100 * .93 ** i)));
  assert.deepEqual(steps([...fade, 8, 40, 90, ...fade]), [1, 1]);
});

test('a wheel turned without stopping keeps stepping, no faster than the page travels', () => {
  assert.equal(steps(Array(60).fill(100), { gap: 50 }).length, 5);
});
