// @ts-check
// Where each section fits one window, landing.css snaps scrolling to them. Browsers disagree on
// what a wheel does there: Chrome returns to the start after a single notch. So the wheel is read
// here instead, one window per notch or swipe. Keys, touch and the scrollbar stay with the browser.

/** A pause this long ends a swipe. */
const QUIET_MS = 160;
/** One window's travel; no second step starts before it is over. */
const TRAVEL_MS = 700;
/** Below this a stream of events is a swipe fading out, never a wheel being turned. */
const TURNING_DELTA = 40;

/**
 * Turns a stream of wheel events into steps. A trackpad keeps sending ever smaller events after
 * the fingers lift, and those must not count as another step; a wheel turned on and on should.
 * @returns {(delta: number, now: number) => -1 | 0 | 1}
 */
export function createStepper() {
  let lastEvent = -Infinity, lastStep = -Infinity;
  /** @type {number[]} */
  let recent = [];
  return (delta, now) => {
    if (!delta) return 0;
    const size = Math.abs(delta), direction = delta > 0 ? 1 : -1;
    if (now - lastEvent > QUIET_MS || (recent.length && Math.sign(recent[0]) !== direction)) recent = [];
    lastEvent = now;
    const usual = recent.reduce((sum, value) => sum + Math.abs(value), 0) / recent.length;
    const steady = recent.length === 4 && recent.every(value => value === delta);
    const fresh = !recent.length || size >= TURNING_DELTA && (steady || size > usual * 1.4);
    recent = [delta, ...recent].slice(0, 4);
    if (!fresh || now - lastStep < TRAVEL_MS) return 0;
    lastStep = now;
    return direction;
  };
}

/** @param {HTMLElement[]} sections Elements that each start a window, in page order. */
export function scrollByWindow(sections) {
  const root = document.documentElement, step = createStepper();
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');
  window.addEventListener('wheel', event => {
    const snapping = getComputedStyle(root).scrollSnapType !== 'none';
    // Leave zooming, sideways swipes and the demo alone, and any window whose text was enlarged past it.
    if (!snapping || event.defaultPrevented || event.ctrlKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)
      || root.classList.contains('annotating') || sections.some(section => section.offsetHeight > innerHeight + 1)) return;
    event.preventDefault();
    const direction = step(event.deltaY * [1, 40, innerHeight][event.deltaMode], event.timeStamp);
    if (!direction) return;
    const tops = sections.map(section => section.getBoundingClientRect().top);
    // The next section in that direction, a few pixels clear of the one already in place.
    const target = direction > 0 ? tops.find(top => top > 8) : tops.findLast(top => top < -8);
    if (target !== undefined) window.scrollBy({ top: target, behavior: reduced.matches ? 'instant' : 'smooth' });
  }, { passive: false });
}
