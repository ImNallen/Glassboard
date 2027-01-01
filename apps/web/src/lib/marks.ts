import { CYCLE_COLORS, createShape, measureText, placeStep, render, type Point, type Shape, type Tool } from '@glassboard/ui/drawing';

/** A mark drawn by the app's own engine. `hue` picks the rainbow color it starts on; `color` makes it solid. */
export type Mark = { tool: Tool; from: Point; to?: Point; width: number; hue?: number; color?: string; text?: string; step?: number; at?: number; duration?: number };
/** Marks in a space `width` by `height` units large, drawn at `scale` CSS pixels per unit. */
export type Layout = { marks: Mark[]; width: number; height: number; scale?: number };

const SAMPLES = 48;
const ease = (t: number) => 1 - Math.pow(1 - t, 3);
const along = (a: Point, b: Point, t: number): Point => ({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });

/** The points of a mark that has been drawn as far as `progress`. */
function points({ tool, from, to = from }: Mark, progress: number): Point[] {
  if (tool === 'highlighter') return Array.from({ length: Math.max(2, Math.ceil(SAMPLES * progress)) }, (_, i) => {
    const point = along(from, to, i / (SAMPLES - 1));
    return { x: point.x, y: point.y + Math.sin(i / (SAMPLES - 1) * Math.PI * 3) * 1.6 };
  });
  // A pen mark is a wave that settles as it goes.
  if (tool === 'pen' && from.y !== to.y) return Array.from({ length: SAMPLES }, (_, i) => {
    const t = i / (SAMPLES - 1);
    return { x: from.x + (to.x - from.x) * t, y: from.y + Math.sin(t * Math.PI * 5) * (to.y - from.y) * (1 - t * .35) };
  });
  return [from, along(from, to, progress)];
}

function toShape(context: CanvasRenderingContext2D, mark: Mark, elapsed: number): Shape | null {
  const linear = Math.min(1, (elapsed - (mark.at ?? 0)) / (mark.duration ?? 1));
  if (linear <= 0) return null;
  const shape = createShape({ tool: mark.tool, color: mark.color ?? CYCLE_COLORS[0], colorMode: mark.color ? 'solid' : 'rainbow', size: 'medium' }, 0, mark.from);
  shape.width = mark.width;
  shape.hue = (mark.hue ?? 0) / CYCLE_COLORS.length * 360;
  if (mark.tool === 'step') { shape.step = mark.step; placeStep(shape, mark.from); }
  else if (mark.tool === 'text') {
    // The rainbow runs across the finished text, so colors hold still while it is typed.
    const text = mark.text ?? '', size = measureText(context, text, mark.width);
    shape.text = text.slice(0, Math.ceil(text.length * linear));
    shape.points = [mark.from, { x: mark.from.x + size.width, y: mark.from.y + size.height }];
  }
  else shape.points = points(mark, ease(linear));
  return shape;
}

/** Draw a layout's marks on `canvas`, one after another when it first comes into view, or all at once for reduced motion. */
export function drawMarks(canvas: HTMLCanvasElement, measure: () => Layout) {
  const context = canvas.getContext('2d');
  if (!context) return;
  let elapsed = matchMedia('(prefers-reduced-motion: reduce)').matches ? Infinity : 0;
  let layout: Layout;
  function paint() {
    const ratio = (layout.scale ?? 1) * (window.devicePixelRatio || 1);
    const width = Math.round(layout.width * ratio), height = Math.round(layout.height * ratio);
    if (canvas.width !== width || canvas.height !== height) { canvas.width = width; canvas.height = height; }
    render(context!, layout.marks.map(mark => toShape(context!, mark, elapsed)).filter(shape => shape !== null), null, layout.width, layout.height, ratio);
  }
  function fit() { layout = measure(); paint(); }
  function play() {
    const start = performance.now(), end = Math.max(0, ...layout.marks.map(mark => (mark.at ?? 0) + (mark.duration ?? 1)));
    requestAnimationFrame(function tick(now) {
      elapsed = now - start;
      if (elapsed < end) requestAnimationFrame(tick); else elapsed = Infinity;
      paint();
    });
  }
  new ResizeObserver(fit).observe(canvas);
  fit();
  document.fonts.ready.then(fit);
  if (elapsed) return;
  const visibility = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    visibility.disconnect();
    play();
  }, { threshold: .35 });
  visibility.observe(canvas);
}
