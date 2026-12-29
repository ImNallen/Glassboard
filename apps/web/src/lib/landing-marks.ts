import type { Layout, Mark } from './marks';

/** The page's own words, marked up: positions follow the elements they point at. */
export function heroMarks(hero: HTMLElement): Layout {
  const origin = hero.getBoundingClientRect();
  const boxes = (name: string) => [...hero.querySelector(`[data-mark="${name}"]`)?.getClientRects() ?? []]
    .filter(box => box.width).map(box => ({ left: box.left - origin.left, right: box.right - origin.left, top: box.top - origin.top, bottom: box.bottom - origin.top }));
  const marks: Mark[] = [];
  const [word] = boxes('circle'), [button] = boxes('try'), [note] = boxes('note');
  if (word) {
    const em = parseFloat(getComputedStyle(hero.querySelector('h1')!).fontSize), middle = (word.top + word.bottom) / 2 + em * .06;
    marks.push({ tool: 'ellipse', from: { x: word.left - em * .08, y: middle - em * .66 }, to: { x: word.right + em * .48, y: middle + em * .66 }, width: Math.max(5, em / 16), hue: 2, at: 500, duration: 800 });
  }
  if (matchMedia('(min-width: 761px)').matches) boxes('highlight').forEach((box, i) => {
    const y = (box.top + box.bottom) / 2;
    marks.push({ tool: 'highlighter', from: { x: box.left + 9, y }, to: { x: box.right - 9, y }, width: 5, hue: 4, at: 1500 + i * 400, duration: 400 });
  });
  if (note && button) marks.push(
    { tool: 'arrow', from: { x: note.left - 18, y: note.top + 12 }, to: { x: button.right + 22, y: button.top + 30 }, width: 8, hue: 0, at: 2300, duration: 500 },
    { tool: 'text', from: { x: note.left, y: note.top }, width: 5, hue: 4, text: 'This whole page is a canvas', at: 2900, duration: 700 },
  );
  return { marks, width: origin.width, height: origin.height };
}

/** Marks over the 1200 by 700 sample app in ChartScene.astro. */
export function chartMarks(canvas: HTMLCanvasElement): Layout {
  return {
    width: 1200, height: 700, scale: canvas.clientWidth / 1200,
    marks: [
      { tool: 'ellipse', from: { x: 690, y: 288 }, to: { x: 874, y: 396 }, width: 5, hue: 3, at: 300, duration: 700 },
      { tool: 'text', from: { x: 290, y: 392 }, width: 4, hue: 4, text: 'signup form broke here', at: 1200, duration: 600 },
      { tool: 'arrow', from: { x: 590, y: 402 }, to: { x: 676, y: 364 }, width: 5, hue: 4, at: 1900, duration: 400 },
      { tool: 'highlighter', from: { x: 238, y: 578 }, to: { x: 1130, y: 578 }, width: 5, hue: 2, at: 2600, duration: 600 },
    ],
  };
}

const EXAMPLES: Record<string, Mark[]> = {
  arrow: [{ tool: 'arrow', from: { x: 5, y: 124 }, to: { x: 215, y: 54 }, width: 8, color: '#f46b78' }],
  pen: [{ tool: 'pen', from: { x: 5, y: 90 }, to: { x: 235, y: 136 }, width: 8, color: '#669df0' }],
  rectangle: [{ tool: 'rectangle', from: { x: 5, y: 34 }, to: { x: 221, y: 146 }, width: 8, color: '#4dcaa0' }],
  ellipse: [{ tool: 'ellipse', from: { x: 5, y: 30 }, to: { x: 221, y: 150 }, width: 8 }],
  // A step badge's radius is 6 plus twice its width.
  step: ['#f46b78', '#f2c85b', '#4dcaa0'].map((color, i) => ({ tool: 'step', from: { x: 34 + i * 88, y: 90 }, width: 13, color, step: i + 1 })),
  eraser: [[5, 88], [174, 234]].map(([from, to]) => ({ tool: 'pen', from: { x: from, y: 90 }, to: { x: to, y: 90 }, width: 8, color: '#a184e8' })),
  text: [{ tool: 'text', from: { x: 2, y: 68 }, width: 8, hue: 4, text: 'This one' }],
  highlighter: [{ tool: 'highlighter', from: { x: 20, y: 91 }, to: { x: 244, y: 91 }, width: 8, color: '#f2c85b' }],
};
/** One tool's example, in a 272 by 180 space. */
export function toolMarks(canvas: HTMLCanvasElement): Layout {
  return { width: 272, height: 180, scale: canvas.clientWidth / 272, marks: EXAMPLES[canvas.dataset.tool ?? ''] ?? [] };
}
