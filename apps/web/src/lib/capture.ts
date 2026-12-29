import { toCanvas } from 'html-to-image';

const PAINT = ['display', 'fill', 'stroke', 'stroke-width', 'stroke-linecap', 'stroke-linejoin', 'font-weight'];

/**
 * html-to-image copies what is inside an SVG as it stands, without its stylesheet rules. Write
 * the rendered values as attributes, which look the same on the page, and return a function
 * that puts the originals back.
 */
function inlineSvgPaint(root: Element) {
  const originals: [Element, string, string | null][] = [];
  const resolved = [...root.querySelectorAll('svg *')].map(element => {
    const style = getComputedStyle(element);
    return { element, values: PAINT.map(name => style.getPropertyValue(name)) };
  });
  for (const { element, values } of resolved) PAINT.forEach((name, i) => {
    originals.push([element, name, element.getAttribute(name)]);
    element.setAttribute(name, values[i]);
  });
  return () => originals.forEach(([element, name, value]) => value === null ? element.removeAttribute(name) : element.setAttribute(name, value));
}

/** Freeze the visible landing page, excluding Glassboard's editor and controls. */
export async function capturePage(): Promise<HTMLCanvasElement> {
  await document.fonts.ready;
  const scale = window.devicePixelRatio || 1;
  const viewport = { width: window.innerWidth, height: window.innerHeight, x: window.scrollX, y: window.scrollY };
  const background = getComputedStyle(document.documentElement).backgroundColor;
  // Keep the root's font metrics and scrollbar gutter in the rendered document.
  // Rendering only body gives rem units a different root and omits the gutter.
  const root = document.documentElement;
  // html-to-image rounds down font-size. Copy the complete font shorthand instead
  // so balanced headings and text near a wrap boundary keep their original lines.
  const includeStyleProperties = [...getComputedStyle(root)].filter(property => property !== 'font-size');
  includeStyleProperties.push('font');
  const restoreSvgPaint = inlineSvgPaint(root);
  const render = () => toCanvas(root, {
    // Render only the visible part. The whole page at a high pixel ratio can exceed the
    // largest canvas html-to-image makes, and it would then shrink the picture.
    width: viewport.width,
    height: viewport.height,
    style: {
      height: `${Math.max(root.scrollHeight, viewport.height)}px`,
      transform: `translate(${-viewport.x}px, ${-viewport.y}px)`,
      transformOrigin: '0 0',
      overflow: 'visible',
    },
    pixelRatio: scale,
    backgroundColor: background,
    includeStyleProperties,
    filter: element => element.tagName !== 'HEAD' && !element.classList?.contains('glassboard-layer'),
  });
  // Safari paints the first render before the images inside it have loaded, so marks and icons
  // go missing. They are ready by the second.
  const page = await ('GestureEvent' in window ? render().then(render) : render()).finally(restoreSvgPaint);
  // Cloning is asynchronous. Do not display a frame whose layout was rendered
  // across two different viewports or scroll positions.
  if (window.innerWidth !== viewport.width || window.innerHeight !== viewport.height
    || window.scrollX !== viewport.x || window.scrollY !== viewport.y
    || (window.devicePixelRatio || 1) !== scale) {
    throw new Error('The page moved or resized during capture. Try again.');
  }
  const image = document.createElement('canvas');
  image.width = Math.round(viewport.width * scale);
  image.height = Math.round(viewport.height * scale);
  const context = image.getContext('2d');
  if (!context) throw new Error('Could not capture the page. Try again.');
  context.fillStyle = background;
  context.fillRect(0, 0, image.width, image.height);
  context.drawImage(page, 0, 0);
  return image;
}
