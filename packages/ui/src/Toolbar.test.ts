// @vitest-environment jsdom
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { fromStore, writable } from 'svelte/store';
import Toolbar from './Toolbar.svelte';
import { createErrors } from './lib/errors.svelte';
import { action, defaults, expandToolbar, toolbarPointer, type Session, type ToolbarPosition } from './lib/session';
import { shortcutLabel } from './lib/shortcuts';

vi.mock('./lib/session', async importOriginal => ({
  ...await importOriginal<typeof import('./lib/session')>(),
  action: vi.fn().mockResolvedValue(undefined),
  expandToolbar: vi.fn().mockResolvedValue(undefined),
  toolbarPointer: vi.fn().mockResolvedValue(() => {}),
}));

let toolbar: ReturnType<typeof mount> | undefined;
beforeEach(() => { vi.useFakeTimers(); vi.clearAllMocks(); });
afterEach(async () => {
  if (toolbar) await unmount(toolbar);
  toolbar = undefined;
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  delete (document as Partial<Document>).elementFromPoint;
  document.body.replaceChildren();
});

async function setup(position: ToolbarPosition = 'bottom') {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: 'draw',
    preferences: { ...defaults.preferences, toolbarPosition: position } });
  const current = fromStore(store);
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host: 'page' } });
  await tick();
  return store;
}

function button(label: string) { return document.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!; }
async function hover(node: HTMLElement) {
  node.dispatchEvent(new Event('pointerenter'));
  await vi.advanceTimersByTimeAsync(200);
  await tick();
}

it.each(['bottom', 'left', 'right'] as const)('shows tool and color shortcuts outside the %s scrolling toolbar', async position => {
  await setup(position);
  expect([...document.querySelectorAll('.tool-group button')].map(node => node.getAttribute('aria-label'))).toEqual(['Arrow', 'Pen', 'Square', 'Circle', 'Step', 'Eraser', 'Text', 'Highlighter']);
  const pen = button('Pen');
  expect(pen.hasAttribute('title')).toBe(false);
  await hover(pen);
  let tip = document.querySelector('[role="tooltip"]')!;
  expect(tip.textContent).toContain('Pen');
  expect(tip.textContent).toContain(shortcutLabel('CommandOrControl+2'));
  expect(tip.closest('.toolbar')).toBeNull();
  expect(pen.getAttribute('aria-describedby')).toBe(tip.id);
  expect(expandToolbar).toHaveBeenLastCalledWith(true);

  pen.dispatchEvent(new Event('pointerleave'));
  await hover(button('Green'));
  tip = document.querySelector('[role="tooltip"]')!;
  expect(tip.textContent).toContain('Green');
  expect(tip.querySelector('kbd')?.textContent).toBe('5');
  expect(pen.hasAttribute('aria-describedby')).toBe(false);
  button('Green').dispatchEvent(new Event('pointerleave'));
  await vi.advanceTimersByTimeAsync(150);
  await tick();
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
  expect(expandToolbar).toHaveBeenLastCalledWith(false);
});

it('supports keyboard focus and dismisses on click and window blur', async () => {
  await setup();
  const eraser = button('Eraser');
  eraser.focus();
  await tick();
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain(shortcutLabel('CommandOrControl+E'));
  eraser.click();
  flushSync();
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
  await hover(button('Rainbow'));
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Changes as you draw');
  window.dispatchEvent(new Event('blur'));
  flushSync();
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
});

it('does not show a stale hint after the pointer leaves before the delay', async () => {
  await setup();
  button('Arrow').dispatchEvent(new Event('pointerenter'));
  button('Arrow').dispatchEvent(new Event('pointerleave'));
  await vi.advanceTimersByTimeAsync(400);
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
});

// WebKit may not send DOM pointer events until the toolbar is clicked. Native
// cursor samples must provide the same hover behavior without changing focus.
it('shows and updates unfocused tooltips from native cursor samples without a click', async () => {
  const store = await setup();
  store.update(session => ({ ...session, tutorial: null }));
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(true);
  const focus = vi.spyOn(HTMLElement.prototype, 'focus');
  let hit: Element | null = button('Arrow').querySelector('svg');
  const hitTest = vi.fn(() => hit);
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: hitTest });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  await sample({ near: true, x: 50, y: 40 });
  // Repeated samples over the same button must not restart the delay.
  for (let i = 0; i < 4; i++) {
    await vi.advanceTimersByTimeAsync(80);
    await sample({ near: true, x: 50, y: 40 });
  }
  expect(hitTest).toHaveBeenCalledWith(50, 40);
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Arrow');
  expect(focus).not.toHaveBeenCalled();

  hit = button('Green');
  await sample({ near: true, x: 400, y: 40 });
  await tick();
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Green');
  hit = document.querySelector('[role="tooltip"]');
  await sample({ near: false, x: 400, y: 10 });
  await vi.advanceTimersByTimeAsync(200);
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Green');

  hit = button('Green');
  await sample({ near: true, x: 400, y: 40 });
  button('Green').click();
  await sample({ near: true, x: 400, y: 40 });
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('[role="tooltip"]')).toBeNull();

  await sample(null);
  hit = button('Arrow');
  await sample({ near: true, x: 50, y: 40 });
  await vi.advanceTimersByTimeAsync(200);
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain('Arrow');
  await sample(null);
  await vi.advanceTimersByTimeAsync(500);
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(true);
});

it('keeps a tooltip and mirrors hover while native samples cross gaps between buttons', async () => {
  await setup();
  let hit: Element | null = button('Pen');
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: vi.fn(() => hit) });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  const tooltip = () => document.querySelector('[role="tooltip"]')?.textContent ?? '';
  await sample({ near: true, x: 80, y: 40 });
  await vi.advanceTimersByTimeAsync(200);
  expect(tooltip()).toContain('Pen');
  expect(button('Pen').classList.contains('pointer-hover')).toBe(true);
  // The divider and the bar's padding are part of the toolbar: the tooltip waits for the next button.
  hit = document.querySelector('.toolbar .divider');
  await sample({ near: true, x: 300, y: 40 });
  await vi.advanceTimersByTimeAsync(300);
  expect(tooltip()).toContain('Pen');
  expect(button('Pen').classList.contains('pointer-hover')).toBe(false);
  hit = button('Black');
  await sample({ near: true, x: 320, y: 40 });
  await tick();
  expect(tooltip()).toContain('Black');
  // Leaving the toolbar hides it.
  hit = document.body;
  await sample({ near: false, x: 320, y: 5 });
  await vi.advanceTimersByTimeAsync(200);
  expect(document.querySelector('[role="tooltip"]')).toBeNull();
  expect(document.querySelector('.pointer-hover')).toBeNull();
});

it.each(['dom', 'native'] as const)('keeps the tooltip when the pointer returns from it to its button (%s)', async source => {
  await setup();
  const tooltip = () => document.querySelector<HTMLElement>('[role="tooltip"]');
  let hit: Element | null = button('Pen');
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: vi.fn(() => hit) });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  const pointTo = async (node: Element, from?: Element) => {
    hit = node;
    if (source === 'native') { await sample({ near: true, x: 80, y: 40 }); return; }
    from?.dispatchEvent(new PointerEvent('pointerleave', { relatedTarget: node }));
    node.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    node.dispatchEvent(new PointerEvent('pointerenter'));
    await tick();
  };
  await pointTo(button('Pen'));
  await vi.advanceTimersByTimeAsync(200);
  expect(tooltip()?.textContent).toContain('Pen');
  await pointTo(tooltip()!, button('Pen'));
  await vi.advanceTimersByTimeAsync(300);
  expect(tooltip()?.textContent).toContain('Pen');
  // Leaving the tooltip schedules its dismissal; landing back on the button keeps or restores it.
  tooltip()!.dispatchEvent(new PointerEvent('pointerleave'));
  await pointTo(button('Pen'), tooltip()!);
  await vi.advanceTimersByTimeAsync(300);
  expect(tooltip()?.textContent).toContain('Pen');
});

it('stays open when pinned, even after the tutorial and with the cursor away', async () => {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null });
  const current = fromStore(store);
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host: 'page', pinned: true } });
  await tick();
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(false);
  window.dispatchEvent(new MouseEvent('mouseout'));
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(false);
});

it.each([['window', true], ['page', true], ['capture', false]] as const)('in a %s host, follows the native cursor and window size: %s', async (host, native) => {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null });
  const current = fromStore(store);
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host } });
  await tick();
  expect(vi.mocked(toolbarPointer).mock.calls.length > 0).toBe(native);
  expect(vi.mocked(expandToolbar).mock.calls.length > 0).toBe(native);
  expect(Boolean(document.querySelector('.fade-button'))).toBe(native);
});

it('reveals on a nearby pointer in a page, but leaves that to the native window otherwise', async () => {
  for (const host of ['page', 'window'] as const) {
    const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null });
    const current = fromStore(store);
    toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host } });
    await tick();
    await vi.advanceTimersByTimeAsync(300);
    const toolbarHost = document.querySelector('.toolbar-host')!;
    expect(toolbarHost.classList.contains('collapsed')).toBe(true);
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 0, clientY: 0 }));
    await vi.advanceTimersByTimeAsync(0);
    expect(toolbarHost.classList.contains('collapsed')).toBe(host === 'window');
    await unmount(toolbar);
    toolbar = undefined;
    document.body.replaceChildren();
  }
});

it.each(['window', 'page', 'capture'] as const)('in a %s host, cycles the drawing size from Small to Large and back', async host => {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null });
  const current = fromStore(store);
  const onsave = vi.fn(async (preferences: Session['preferences']) => store.update(session => ({ ...session, preferences })));
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host, onsave, pinned: true } });
  await tick();
  const sizeButton = () => document.querySelector<HTMLButtonElement>('button[aria-label^="Size:"]')!;
  const seen = [];
  for (let i = 0; i < 4; i++) {
    seen.push(sizeButton().getAttribute('aria-label'));
    sizeButton().click();
    await vi.advanceTimersByTimeAsync(0); await tick();
  }
  expect(seen).toEqual(['Size: Medium. Switch to Large', 'Size: Large. Switch to Small', 'Size: Small. Switch to Medium', 'Size: Medium. Switch to Large']);
  expect(onsave.mock.calls.map(([preferences]) => preferences.size)).toEqual(['large', 'small', 'medium', 'large']);
  await hover(sizeButton());
  const tip = document.querySelector('[role="tooltip"]')!;
  expect(tip.querySelector('.tooltip-heading span')?.textContent).toBe('Size: Large');
  expect(tip.querySelector('kbd')?.textContent).toBe('[ ]');
  expect(tip.textContent).toContain('Click for Small');
});

it('switches Square and Circle between outline and filled on a click of the selected tool', async () => {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null });
  const current = fromStore(store);
  const onsave = vi.fn(async (preferences: Session['preferences']) => store.update(session => ({ ...session, preferences })));
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host: 'page', onsave, pinned: true } });
  await tick();
  const click = async (label: string) => { button(label).click(); await vi.advanceTimersByTimeAsync(0); await tick(); };
  const tooltip = async (label: string) => {
    await hover(button(label));
    const text = document.querySelector('[role="tooltip"]')!.textContent;
    button(label).dispatchEvent(new Event('pointerleave'));
    return text;
  };
  const solidIcons = () => [...document.querySelectorAll('.tool-group button')].filter(node => node.querySelector('svg')?.getAttribute('fill') !== 'none').map(node => node.getAttribute('aria-label'));

  expect(await tooltip('Square')).not.toContain('Click for');
  await click('Square');
  expect(await tooltip('Square')).toContain('Click for Filled');
  expect(await tooltip('Circle')).not.toContain('Click for');
  expect(solidIcons()).toEqual([]);
  await click('Square');
  expect(await tooltip('Square')).toContain('Click for Outline');
  expect(solidIcons()).toEqual(['Square', 'Circle']);
  expect(button('Square').getAttribute('aria-pressed')).toBe('true');
  await click('Square');
  await click('Square');
  await click('Pen');
  await click('Pen');
  await click('Circle');
  expect(await tooltip('Circle')).toContain('Click for Outline');
  await click('Circle');
  expect(onsave.mock.calls.map(([{ tool, fill }]) => [tool, fill])).toEqual([
    ['rectangle', false], ['rectangle', true], ['rectangle', false], ['rectangle', true],
    ['pen', true], ['pen', true], ['ellipse', true], ['ellipse', false],
  ]);
});

type CompactOptions = { position?: ToolbarPosition; host?: 'window' | 'page' | 'capture'; pinned?: boolean; oncapture?: () => void };
async function setupCompact({ position = 'bottom', host = 'page', pinned = true, oncapture }: CompactOptions = {}) {
  const store = writable<Session>({ ...structuredClone(defaults), mode: 'draw', tutorial: null,
    preferences: { ...defaults.preferences, toolbarLayout: 'compact', toolbarPosition: position } });
  const current = fromStore(store);
  const onsave = vi.fn(async (preferences: Session['preferences']) => store.update(session => ({ ...session, preferences })));
  toolbar = mount(Toolbar, { target: document.body, props: { get session() { return current.current; }, errors: createErrors(() => current.current), host, onsave, pinned, oncapture } });
  await tick();
  return { store, onsave };
}
const labels = (selector: string) => [...document.querySelectorAll(selector)].map(node => node.getAttribute('aria-label'));
const popup = () => document.querySelector<HTMLElement>('.toolbar-popup');
async function settle() { await vi.advanceTimersByTimeAsync(0); await tick(); }
async function press(label: string) { button(label).click(); await settle(); }
async function pointAt(node: Element) { node.dispatchEvent(new Event('pointerover', { bubbles: true })); await tick(); }

it('renders only the compact bar controls', async () => {
  await setupCompact({ oncapture: () => {} });
  expect(labels('.toolbar > button')).toEqual(['Arrow', 'Screenshot', 'Eraser', 'Color: Rainbow', 'Stroke settings', 'Clear this display']);
  expect(document.querySelectorAll('.toolbar > .divider')).toHaveLength(1);
  for (const selector of ['.tool-row', '.tool-group', '.toolbar-colors', '.fade-button', 'button[aria-label="Undo"]', 'button[aria-label="Redo"]', 'button[aria-label^="Size:"]', '.toolbar-popup']) {
    expect(document.querySelector(selector)).toBeNull();
  }
  expect(document.querySelector('.toolbar-host')?.classList.contains('compact')).toBe(true);
});

it('opens the drawing tools from the tool slot and remembers the chosen tool', async () => {
  const { onsave } = await setupCompact();
  const slot = document.querySelector<HTMLButtonElement>('.tool-slot')!;
  expect(slot.getAttribute('aria-expanded')).toBe('false');
  await pointAt(slot.querySelector('svg')!);
  expect(popup()?.getAttribute('role')).toBe('group');
  expect(popup()?.getAttribute('aria-label')).toBe('Drawing tools');
  expect(labels('.tools-popup button')).toEqual(['Arrow', 'Pen', 'Square', 'Circle', 'Step', 'Text', 'Highlighter']);
  expect(slot.getAttribute('aria-expanded')).toBe('true');
  expect(expandToolbar).toHaveBeenLastCalledWith(true);
  await hover(document.querySelector<HTMLButtonElement>('.tools-popup button[aria-label="Pen"]')!);
  expect(document.querySelector('[role="tooltip"]')?.textContent).toContain(shortcutLabel('CommandOrControl+2'));
  document.querySelector<HTMLButtonElement>('.tools-popup button[aria-label="Pen"]')!.click();
  await settle();
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ tool: 'pen' }));
  expect(popup()).toBeNull();
  expect(slot.getAttribute('aria-label')).toBe('Pen');
  expect(slot.getAttribute('aria-pressed')).toBe('true');
  expect(slot.querySelector('svg')?.classList.contains('lucide-pencil')).toBe(true);
  await vi.advanceTimersByTimeAsync(300);
  expect(expandToolbar).toHaveBeenLastCalledWith(false);

  await press('Eraser');
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ tool: 'eraser' }));
  expect(button('Eraser').getAttribute('aria-pressed')).toBe('true');
  expect(slot.getAttribute('aria-label')).toBe('Pen');
  expect(slot.getAttribute('aria-pressed')).toBe('false');
  slot.click();
  await settle();
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ tool: 'pen' }));
});

it('toggles fill from the tool slot like the full bar', async () => {
  const { store, onsave } = await setupCompact();
  store.update(session => ({ ...session, preferences: { ...session.preferences, tool: 'rectangle' } }));
  await tick();
  const slot = document.querySelector<HTMLButtonElement>('.tool-slot')!;
  expect(slot.getAttribute('aria-label')).toBe('Square');
  slot.click();
  await settle();
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ tool: 'rectangle', fill: true }));
  expect(slot.querySelector('svg')?.getAttribute('fill')).toBe('currentColor');
});

it('chooses colors from the color popup', async () => {
  const { store, onsave } = await setupCompact();
  await press('Color: Rainbow');
  expect(popup()?.getAttribute('aria-label')).toBe('Drawing color');
  expect(labels('.colors-popup button')).toEqual(['Rainbow', 'Shifting colors: a new color for each shape', 'Black', 'White', 'Green', 'Yellow', 'Red', 'Blue']);
  expect(button('Color: Rainbow').classList.contains('active')).toBe(true);
  expect(button('Rainbow').getAttribute('aria-pressed')).toBe('true');
  await press('Red');
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ color: '#f46b78', colorMode: 'solid' }));
  expect(popup()).toBeNull();
  expect(button('Color: Red').querySelector<HTMLElement>('.color-dot')?.style.background).toBe('rgb(244, 107, 120)');

  await press('Color: Red');
  await press('Shifting colors: a new color for each shape');
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ colorMode: 'cycle' }));
  expect(button('Color: Shifting colors')).not.toBeNull();
  await press('Color: Shifting colors');
  await press('Rainbow');
  expect(button('Color: Rainbow')).not.toBeNull();
  await press('Color: Rainbow');
  await press('Color: Rainbow');
  expect(popup()).toBeNull();

  store.update(session => ({ ...session, preferences: { ...session.preferences, colorMode: 'solid', color: '#12ab34' } }));
  await tick();
  expect(button('Color: #12AB34')).not.toBeNull();
});

it.each(['page', 'capture'] as const)('sets the stroke size and auto-fade in a %s host and keeps the panel open', async host => {
  const { onsave } = await setupCompact({ host });
  await press('Stroke settings');
  expect(button('Stroke settings').getAttribute('aria-expanded')).toBe('true');
  const groups = [...document.querySelectorAll('.stroke-panel [role="group"]')];
  const headings = groups.map(group => document.getElementById(group.getAttribute('aria-labelledby')!)?.textContent);
  expect(headings).toEqual(host === 'capture' ? ['Stroke size'] : ['Stroke size', 'Auto-fade']);
  const segments = (group: Element) => [...group.querySelectorAll('button')];
  expect(segments(groups[0]).map(node => node.textContent)).toEqual(['Small', 'Medium', 'Large']);
  segments(groups[0])[2].click();
  await settle();
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ size: 'large' }));
  expect(popup()?.classList.contains('stroke-panel')).toBe(true);
  expect(segments(groups[0]).map(node => node.getAttribute('aria-pressed'))).toEqual(['false', 'false', 'true']);
  if (host === 'capture') return;
  expect(segments(groups[1]).map(node => node.textContent)).toEqual(['Off', '3s', '5s', '10s']);
  segments(groups[1])[2].click();
  await settle();
  expect(onsave).toHaveBeenLastCalledWith(expect.objectContaining({ autoFadeSeconds: 5 }));
  expect(segments(groups[1])[2].getAttribute('aria-pressed')).toBe('true');
  expect(popup()?.classList.contains('stroke-panel')).toBe(true);
  await press('Stroke settings');
  expect(popup()).toBeNull();
});

it('clears the display from the compact bar', async () => {
  await setupCompact();
  await press('Clear this display');
  expect(action).toHaveBeenCalledWith('clear');
});

it('closes popups on Escape, letting Escape through only when none was open', async () => {
  await setupCompact();
  const windowKeydown = vi.fn();
  window.addEventListener('keydown', windowKeydown);
  await press('Stroke settings');
  const escape = () => button('Stroke settings').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  escape();
  await tick();
  expect(popup()).toBeNull();
  expect(windowKeydown).not.toHaveBeenCalled();
  escape();
  expect(windowKeydown).toHaveBeenCalledTimes(1);
  window.removeEventListener('keydown', windowKeydown);
});

it('closes popups when the pointer moves away, on window blur, and when drawing ends', async () => {
  const { store } = await setupCompact();
  const slot = document.querySelector('.tool-slot')!;
  await pointAt(slot);
  await pointAt(popup()!.querySelector('button')!);
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()?.classList.contains('tools-popup')).toBe(true);
  // Elsewhere on the bar is away from the tool slot.
  await pointAt(button('Eraser'));
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).toBeNull();

  await press('Color: Rainbow');
  await pointAt(button('Eraser'));
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()?.classList.contains('colors-popup')).toBe(true);
  await pointAt(document.body);
  await vi.advanceTimersByTimeAsync(100);
  await pointAt(button('Blue'));
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).not.toBeNull();
  await pointAt(document.body);
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).toBeNull();

  await press('Color: Rainbow');
  window.dispatchEvent(new Event('blur'));
  await tick();
  expect(popup()).toBeNull();

  await press('Stroke settings');
  store.update(session => ({ ...session, mode: 'hidden' }));
  await tick();
  expect(popup()).toBeNull();
});

it('places the tooltip beyond an open popup', async () => {
  await setupCompact();
  await pointAt(document.querySelector('.tool-slot')!);
  const toolbarHost = document.querySelector<HTMLElement>('.toolbar-host')!;
  expect(toolbarHost.style.getPropertyValue('--popup-extent')).toBe('6px');
  await pointAt(document.body);
  await vi.advanceTimersByTimeAsync(300);
  expect(toolbarHost.style.getPropertyValue('--popup-extent')).toBe('');
});

it('opens the drawing tools from native cursor samples without DOM pointer events', async () => {
  await setupCompact({ host: 'window', pinned: false });
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(true);
  let hit: Element | null = document.querySelector('.tool-slot svg');
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: vi.fn(() => hit) });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  await sample({ near: true, x: 20, y: 40 });
  await tick();
  expect(popup()?.classList.contains('tools-popup')).toBe(true);
  expect(expandToolbar).toHaveBeenLastCalledWith(true);
  // Escape stays closed while samples keep reporting the slot; leaving and coming back reopens it.
  document.querySelector<HTMLButtonElement>('.tool-slot')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
  await tick();
  expect(popup()).toBeNull();
  for (let i = 0; i < 3; i++) { await sample({ near: true, x: 20, y: 40 }); await vi.advanceTimersByTimeAsync(16); }
  expect(popup()).toBeNull();
  hit = document.querySelector('.toolbar .divider');
  await sample({ near: true, x: 100, y: 40 });
  hit = document.querySelector('.tool-slot svg');
  await sample({ near: true, x: 20, y: 40 });
  await tick();
  expect(popup()?.classList.contains('tools-popup')).toBe(true);
  hit = popup()!.querySelector('button');
  await sample({ near: true, x: 20, y: 10 });
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).not.toBeNull();
  hit = null;
  await sample({ near: false, x: 20, y: 200 });
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).toBeNull();
  await vi.advanceTimersByTimeAsync(300);
  expect(document.querySelector('.toolbar-host')?.classList.contains('collapsed')).toBe(true);
});

it('keeps the drawing tools open while the pointer heads for them across other buttons', async () => {
  await setupCompact({ host: 'window', pinned: false });
  const tooltip = () => document.querySelector('[role="tooltip"]')?.textContent ?? '';
  // The tools popup spans x 0–200 above the bar, its bottom edge at y 40; the slot is below at y 70.
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return this.classList.contains('toolbar-popup') ? new DOMRect(0, 0, 200, 40) : new DOMRect();
  });
  let hit: Element | null = document.querySelector('.tool-slot svg');
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: vi.fn(() => hit) });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  const slot = document.querySelector('.tool-slot')!;
  await sample({ near: true, x: 20, y: 70 });
  await vi.advanceTimersByTimeAsync(200);
  expect(popup()?.classList.contains('tools-popup')).toBe(true);
  expect(tooltip()).toContain('Arrow');
  expect(slot.classList.contains('pointer-hover')).toBe(true);

  // Crossing the eraser on the way up neither closes the tools nor moves hover, as long as the pointer keeps moving.
  hit = button('Eraser');
  for (const [x, y] of [[50, 60], [60, 55], [65, 50]]) {
    await sample({ near: true, x, y });
    await vi.advanceTimersByTimeAsync(200);
  }
  expect(popup()).not.toBeNull();
  expect(tooltip()).toContain('Arrow');
  expect(button('Eraser').classList.contains('pointer-hover')).toBe(false);
  hit = popup()!.querySelector('button[aria-label="Pen"]');
  await sample({ near: true, x: 70, y: 30 });
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).not.toBeNull();
  expect(tooltip()).toContain('Pen');

  // Pausing on the way means the pointer was after the eraser instead.
  hit = slot.querySelector('svg');
  await sample({ near: true, x: 20, y: 70 });
  hit = button('Eraser');
  await sample({ near: true, x: 60, y: 55 });
  await sample({ near: true, x: 60, y: 55 });
  await vi.advanceTimersByTimeAsync(300);
  expect(tooltip()).toContain('Eraser');
  expect(button('Eraser').classList.contains('pointer-hover')).toBe(true);
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).toBeNull();

  // Moving away from the popup closes it as before.
  hit = slot.querySelector('svg');
  await sample({ near: true, x: 20, y: 70 });
  expect(popup()).not.toBeNull();
  hit = button('Stroke settings');
  await sample({ near: true, x: 150, y: 70 });
  await vi.advanceTimersByTimeAsync(300);
  expect(popup()).toBeNull();
});

it('keeps a clicked popup open while the pointer rests on the bar on its way', async () => {
  await setupCompact({ host: 'window', pinned: false });
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return this.classList.contains('toolbar-popup') ? new DOMRect(30, 0, 220, 40) : new DOMRect();
  });
  let hit: Element | null = button('Color: Rainbow');
  Object.defineProperty(document, 'elementFromPoint', { configurable: true, value: vi.fn(() => hit) });
  const sample = vi.mocked(toolbarPointer).mock.calls[0][0];
  await sample({ near: true, x: 110, y: 70 });
  await press('Color: Rainbow');
  await sample({ near: true, x: 110, y: 70 });
  hit = button('Stroke settings');
  await sample({ near: true, x: 140, y: 60 });
  await vi.advanceTimersByTimeAsync(1000);
  expect(popup()?.classList.contains('colors-popup')).toBe(true);
});

it('switches between the compact and full bars live', async () => {
  const { store } = await setupCompact();
  await press('Color: Rainbow');
  store.update(session => ({ ...session, preferences: { ...session.preferences, toolbarLayout: 'full' } }));
  await tick();
  expect(document.querySelector('.tool-slot')).toBeNull();
  expect(popup()).toBeNull();
  expect(labels('.tool-group button')).toEqual(['Arrow', 'Pen', 'Square', 'Circle', 'Step', 'Eraser', 'Text', 'Highlighter']);
  expect(document.querySelector('.toolbar-host')?.classList.contains('compact')).toBe(false);
  store.update(session => ({ ...session, preferences: { ...session.preferences, toolbarLayout: 'compact' } }));
  await tick();
  expect(document.querySelector('.tool-row')).toBeNull();
  expect(document.querySelector('.tool-slot')).not.toBeNull();
});

it.each([['bottom', 'left', 'calc(100% + 7px)'], ['left', 'left', 'calc(100% + 7px)'], ['right', 'right', 'calc(100% + 7px)']] as const)('places compact popups for a %s toolbar', async (position, side, offset) => {
  const style = document.createElement('style');
  // Vitest stubs CSS imports, and packages/ui has no Node types, so read the stylesheet through an untyped import.
  const fs: { readFileSync(path: string, encoding: 'utf8'): string } = await import(/* @vite-ignore */ 'node:fs' as string);
  style.textContent = fs.readFileSync(decodeURIComponent(import.meta.url.replace(/^file:\/\//, '').replace(/[^/]+$/, 'toolbar.css')), 'utf8');
  document.head.append(style);
  await setupCompact({ position });
  const placement = () => {
    const { top, bottom, left, right, width, flexDirection } = getComputedStyle(popup()!);
    return { top, bottom, left, right, width, flexDirection };
  };
  await pointAt(document.querySelector('.tool-slot')!);
  const tools = placement();
  await press('Color: Rainbow');
  const colors = placement();
  await press('Stroke settings');
  const stroke = placement();
  style.remove();
  if (position === 'bottom') {
    expect([tools.bottom, tools.left, tools.flexDirection]).toEqual(['calc(100% + 7px)', '-1px', 'row']);
    expect([colors.bottom, colors.left]).toEqual(['calc(100% + 7px)', '31px']);
    expect([stroke.bottom, stroke.left]).toEqual(['calc(100% + 11px)', '-1px']);
    return;
  }
  expect(document.querySelector('.toolbar')?.getAttribute('aria-orientation')).toBe('vertical');
  expect([tools[side], tools.top, tools.flexDirection, tools.width]).toEqual([offset, '-1px', 'column', '40px']);
  expect([colors[side], colors.top, colors.flexDirection]).toEqual([offset, '31px', 'column']);
  expect([stroke[side], stroke.top]).toEqual(['calc(100% + 11px)', '-1px']);
});
