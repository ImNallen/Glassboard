import { createDither, type Box, type Rgb } from './dither.mjs';

const FRAME_MS = 50;
/** Where the loop starts, and the frame that stays up for reduced motion: a moment with a clear swell. */
const START_SECONDS = 20;

function color(name: string): Rgb {
  const value = parseInt(getComputedStyle(document.documentElement).getPropertyValue(name).trim().slice(1), 16);
  return [value >> 16 & 255, value >> 8 & 255, value & 255];
}

/** Where the `[data-dither-clear]` elements sit inside `host`. */
function words(host: HTMLElement): Box[] {
  const origin = host.getBoundingClientRect();
  return [...host.querySelectorAll('[data-dither-clear]')].map(element => element.getBoundingClientRect())
    .map(({ left, right, top, bottom }) => ({ left: left - origin.left, right: right - origin.left, top: top - origin.top, bottom: bottom - origin.top }));
}

/** Animate the dithered waves behind `host`, only while it is on screen and motion is welcome. */
export function startDither(canvas: HTMLCanvasElement, host: HTMLElement) {
  const context = canvas.getContext('2d');
  if (!context) return;
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  const dark = matchMedia('(prefers-color-scheme: dark)');
  let dither: ReturnType<typeof createDither>;
  let image: ImageData;
  let dense: Rgb, sparse: Rgb;
  let seconds = START_SECONDS, last = 0, frame = 0, visible = false;

  function paint() {
    dither.paint(image.data, seconds, dense, sparse);
    context!.putImageData(image, 0, 0);
  }
  function fit() {
    const { clientWidth: width, clientHeight: height } = host, small = !matchMedia('(min-width: 761px)').matches, pixel = small ? 3 : 4;
    if (!width || !height) return;
    dither = createDither({ width, height, pixel, reach: small ? .36 : .42, waveSize: small ? 240 : 460, clear: words(host), room: small ? 70 : 130 });
    canvas.width = dither.columns; canvas.height = dither.rows;
    canvas.style.width = `${dither.columns * pixel}px`; canvas.style.height = `${dither.rows * pixel}px`;
    image = context!.createImageData(dither.columns, dither.rows);
    dense = color('--dither-dense'); sparse = color('--dither-sparse');
    paint();
  }
  function tick(now: number) {
    frame = requestAnimationFrame(tick);
    if (now - last < FRAME_MS) return;
    // A long gap means the tab was asleep; carry on from the same swell.
    seconds += Math.min(now - last, FRAME_MS * 2) / 1000;
    last = now;
    paint();
  }
  function update() {
    cancelAnimationFrame(frame);
    if (visible && !reduced.matches) { last = performance.now(); frame = requestAnimationFrame(tick); }
  }
  // The border box, because the demo widens the hero with padding.
  new ResizeObserver(fit).observe(host, { box: 'border-box' });
  new IntersectionObserver(([entry]) => { visible = entry.isIntersecting; update(); }).observe(host);
  dark.addEventListener('change', fit);
  reduced.addEventListener('change', update);
  document.fonts.ready.then(fit);
}
