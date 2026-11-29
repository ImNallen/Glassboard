<script lang="ts">
  import { Scan, Undo2, Redo2, Trash2, Infinity as InfinityIcon, SlidersHorizontal, X } from '@lucide/svelte';
  import { onMount, tick } from 'svelte';
  import { createToolbarHints } from './lib/toolbar-hints.svelte';
  import { number, t } from './lib/i18n.svelte';
  import { COLOR_SHORTCUTS, keyLabel, SIZE_SHORTCUTS, TOOL_SHORTCUTS } from './lib/shortcuts';
  import { rainbowPreview, sameColor, shiftingPreview, swatchColor, swatchName } from './lib/swatches';
  import { TOOL_ICONS } from './lib/tool-icons';
  import type { Errors } from './lib/errors.svelte';
  import { action, expandToolbar, savePreferences, toolbarPointer, type Action, type Preferences, type Session } from './lib/session';
  import { AUTO_FADE_OPTIONS, FILLABLE_TOOLS, STROKE_SIZE_NAMES, STROKE_SIZES, strokeWidth, type Tool } from './lib/drawing';
  /**
   * `host` is where the toolbar lives: its own native window, which reports the cursor and resizes to fit; a web page; or the screenshot editor.
   * `pinned` keeps the toolbar open instead of collapsing to the pill when the cursor is away; hosts without a native window use it.
   */
  let { session, errors, host, pinned = false, selectingCapture = false, oncapture, onchoose, onsave = savePreferences }: { session: Session; errors: Errors; host: 'window' | 'page' | 'capture'; pinned?: boolean; selectingCapture?: boolean; oncapture?: () => void; onchoose?: () => void; onsave?: (preferences: Preferences) => Promise<void> } = $props();
  let placement = $derived(session.preferences.toolbarPosition);
  let vertical = $derived(placement !== 'bottom');
  let compact = $derived(session.preferences.toolbarLayout === 'compact');
  // The compact bar opens one popup at a time above it, or beside it on a side.
  let popup = $state<'tools' | 'colors' | 'stroke' | null>(null);
  let popupElement = $state<HTMLDivElement>();
  // Reveal within this distance of the visible toolbar (the native side applies the same margin to its window).
  const REVEAL_MARGIN = 20, COLLAPSE_DELAY = 250;
  let bar: HTMLDivElement;
  let hostElement: HTMLDivElement;
  let tooltip = $state<HTMLDivElement>();
  let near = $state(false);
  let focused = $state(false);
  // Starts as the pill; the toolbar only opens while something holds it open.
  let expanded = $state(false);
  // The pointer is on its way from a popup's button to the popup, crossing other buttons.
  let aiming = false;
  const hints = createToolbarHints({
    get aiming() { return aiming; },
    // The stroke panel leaves no room for a tooltip beyond it in the native window, and its choices name themselves.
    get drawing() { return session.mode === 'draw' && popup !== 'stroke'; },
    get expanded() { return expanded; },
    get placement() { return placement; },
    get host() { return hostElement; },
    get tooltip() { return tooltip; },
    get popup() { return popupElement; },
  });
  const { hint } = hints;
  let holdOpen = $derived(pinned || near || focused || Boolean(hints.tip) || session.tutorial === 'draw' || session.tutorial === 'hide' || Boolean(errors.message) || popup !== null);
  $effect(() => {
    if (holdOpen) { expanded = true; return; }
    const timer = setTimeout(() => expanded = false, COLLAPSE_DELAY);
    return () => clearTimeout(timer);
  });
  function measure(event: PointerEvent) {
    if (host === 'window' || !bar) return;
    const rect = bar.getBoundingClientRect();
    near = event.clientX >= rect.left - REVEAL_MARGIN && event.clientX <= rect.right + REVEAL_MARGIN
      && event.clientY >= rect.top - REVEAL_MARGIN && event.clientY <= rect.bottom + REVEAL_MARGIN;
  }
  onMount(() => {
    let disposed = false, stop = () => {};
    if (host === 'capture') return () => hints.dismiss();
    toolbarPointer(async pointer => {
      near = pointer?.near ?? false;
      // Wait for a collapsed toolbar to reveal before hit-testing its buttons.
      await tick();
      if (disposed) return;
      const target = pointer && expanded && session.mode === 'draw'
        ? document.elementFromPoint(pointer.x, pointer.y) : null;
      trackPointer(target, pointer);
      // WebKit sends this window no hover while another app is active, so samples stand in for :hover.
      if (!aiming) { showHover(target); hints.hoverTarget(target); }
    }).then(fn => { if (disposed) fn(); else stop = fn; }).catch(errors.report);
    return () => { disposed = true; stop(); hints.dismiss(); };
  });
  let history = $derived(selectingCapture ? undefined : session.historyByOverlay[session.activeOverlay]);
  let colorMode = $derived(session.preferences.colorMode);
  let cyclePreview = $derived(shiftingPreview(session.preferences.cycleColors, session.cycleIndex));
  const tools = TOOL_SHORTCUTS.map(tool => ({ ...tool, icon: TOOL_ICONS[tool.id] }));
  let keybindings = $derived(session.preferences.keybindings);
  let colors = $derived(COLOR_SHORTCUTS.flatMap(({ command, slot }) => slot === undefined ? []
    : [{ command, color: swatchColor(session.preferences.swatches, slot), name: swatchName(session.preferences.swatches, slot) }]));
  let size = $derived(session.preferences.size);
  let nextSize = $derived(STROKE_SIZES[(STROKE_SIZES.indexOf(size) + 1) % STROKE_SIZES.length]);
  let sizeKeys = $derived(SIZE_SHORTCUTS.map(({ command }) => keyLabel(keybindings, command)).filter(Boolean).join(' '));
  let fadeSeconds = $derived(session.preferences.autoFadeSeconds);
  let nextFade = $derived(AUTO_FADE_OPTIONS[(AUTO_FADE_OPTIONS.indexOf(fadeSeconds) + 1) % AUTO_FADE_OPTIONS.length]);
  const fadeSpan = (seconds: number) => number(seconds, { style: 'unit', unit: 'second', unitDisplay: 'narrow' });
  const fadeLabel = (seconds: number) => seconds === 0 ? t('Until you return to work') : fadeSpan(seconds);
  const run = (name: Action) => action(name).catch(errors.report);
  async function change(patch: Partial<Preferences>) {
    try { await onsave({ ...session.preferences, ...patch }); return true; }
    catch (e) { errors.report(e); return false; }
  }
  const isActive = (tool: Tool) => !selectingCapture && session.preferences.tool === tool && session.mode === 'draw';
  let fill = $derived(session.preferences.fill);
  const togglesFill = (tool: Tool) => isActive(tool) && FILLABLE_TOOLS.includes(tool);
  const toolHint = (tool: (typeof tools)[number]) => ({ label: t(tool.name), key: keyLabel(keybindings, tool.command), description: togglesFill(tool.id) ? t('Click for {choice}', { choice: fill ? t('Outline') : t('Filled') }) : undefined });
  // Lucide spreads props over its own fill="none", so an undefined fill would paint the icon black.
  const iconFill = (tool: Tool) => fill && FILLABLE_TOOLS.includes(tool) ? 'currentColor' : 'none';
  async function choose(tool: Tool) {
    if (togglesFill(tool)) { await change({ fill: !fill }); return; }
    if (!await change({ tool })) return;
    onchoose?.();
    if (session.mode === 'hidden') await run('show');
  }
  $effect(() => { if (host === 'capture') return; expandToolbar(Boolean(errors.message || hints.tip || popup)).catch(errors.report); });

  // The compact tool slot shows the last drawing tool chosen; the eraser has its own button.
  let slotTool = $state<Tool>('arrow');
  $effect.pre(() => { const tool = session.preferences.tool; if (tool !== 'eraser') slotTool = tool; });
  let slot = $derived(tools.find(tool => tool.id === slotTool)!);
  const eraser = tools.find(tool => tool.id === 'eraser')!;
  const drawingTools = tools.filter(tool => tool.id !== 'eraser');
  let activeColor = $derived(colorMode === 'rainbow' ? { name: t('Rainbow'), preview: rainbowPreview(session.preferences.rainbowColors) }
    : colorMode === 'cycle' ? { name: t('Shifting colors'), preview: cyclePreview }
    : { name: colors.find(({ color }) => sameColor(color, session.preferences.color))?.name ?? session.preferences.color.toUpperCase(), preview: session.preferences.color });
  const fadeOptionLabel = (seconds: number) => seconds === 0 ? t('Off') : fadeSpan(seconds);
  const headingId = $props.id();
  let popupTimer: ReturnType<typeof setTimeout> | undefined;
  function closePopup() {
    clearTimeout(popupTimer);
    popupTimer = undefined;
    popup = null;
    clearTimeout(aimTimer);
    aiming = false;
    aimFrom = null;
  }
  function openPopup(name: NonNullable<typeof popup>) {
    clearTimeout(popupTimer);
    popupTimer = undefined;
    if (popup !== name) aimFrom = null;
    popup = name;
  }
  const togglePopup = (name: 'colors' | 'stroke') => popup === name ? closePopup() : openPopup(name);
  // How long a pointer heading for a popup may pause on the way before the popup closes.
  const AIM_GRACE = 300;
  const TRIGGERS = { tools: '.tool-slot', colors: '.color-trigger', stroke: '.stroke-trigger' } as const;
  type Point = { x: number; y: number };
  // The last point on the open popup's button, and the last point seen while heading from it.
  let aimFrom: Point | null = null;
  let aimLast: Point | null = null;
  let lastTarget: Element | null = null;
  /** Whether `point` lies between `aimFrom` and the popup's facing edge, so the pointer is on its way there. */
  function headingForPopup(point: Point) {
    if (!aimFrom || !popupElement) return false;
    const { left, right, top, bottom } = popupElement.getBoundingClientRect();
    const [a, b] = placement === 'left' ? [{ x: left, y: top }, { x: left, y: bottom }]
      : placement === 'right' ? [{ x: right, y: top }, { x: right, y: bottom }]
      : [{ x: left, y: bottom }, { x: right, y: bottom }];
    const side = (p: Point, q: Point, r: Point) => (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    const sides = [side(aimFrom, a, point), side(a, b, point), side(b, aimFrom, point)];
    return sides.every(value => value >= 0) || sides.every(value => value <= 0);
  }
  let aimTimer: ReturnType<typeof setTimeout> | undefined;
  /** The pointer paused on its way: it was not heading for the popup after all. */
  function aimExpired() {
    aimFrom = null;
    trackPointer(lastTarget, aimLast);
    showHover(lastTarget);
    hints.hoverTarget(lastTarget);
  }
  let overSlot = false;
  /** DOM pointer events and native cursor samples both report what is under the pointer here. */
  function trackPointer(target: Element | null, point?: Point | null) {
    lastTarget = target;
    const wasAiming = aiming;
    aiming = false;
    if (compact) followPopup(target, point ?? null);
    if (!aiming) { clearTimeout(aimTimer); aimLast = null; return; }
    // Restart the grace period while the pointer keeps moving.
    if (!wasAiming || aimLast?.x !== point?.x || aimLast?.y !== point?.y) {
      clearTimeout(aimTimer);
      aimTimer = setTimeout(aimExpired, AIM_GRACE);
    }
    aimLast = point ?? null;
  }
  function followPopup(target: Element | null, point: Point | null) {
    const within = target && hostElement?.contains(target) ? target : null;
    const inSlot = Boolean(within?.closest('.tool-slot'));
    // Native samples repeat every frame, so only entering the slot opens the tools; Escape then stays closed.
    if (inSlot && !overSlot && expanded && session.mode === 'draw') openPopup('tools');
    overSlot = inSlot;
    if (!popup) return;
    const inPopup = Boolean(within?.closest('.toolbar-popup'));
    if (within?.closest(TRIGGERS[popup])) aimFrom = point;
    else if (inPopup) aimFrom = null;
    // A pointer crossing other buttons toward the popup keeps it open and leaves hover where it was.
    else aiming = Boolean(point && headingForPopup(point));
    const stays = aiming || inPopup || (popup === 'tools' ? inSlot : Boolean(within && bar?.contains(within)));
    if (stays) { clearTimeout(popupTimer); popupTimer = undefined; }
    else popupTimer ??= setTimeout(closePopup, COLLAPSE_DELAY);
  }
  /** Mirrors :hover for the button under a native cursor sample. */
  let hoveredButton: Element | null = null;
  function showHover(target: Element | null) {
    const button = target && hostElement?.contains(target) ? target.closest('button') : null;
    if (button === hoveredButton) return;
    hoveredButton?.classList.remove('pointer-hover');
    button?.classList.add('pointer-hover');
    hoveredButton = button;
  }
  function pointerEvent(event: PointerEvent) {
    const target = event.target as Element;
    trackPointer(target, Number.isFinite(event.clientX) ? { x: event.clientX, y: event.clientY } : null);
    // Buttons report entering themselves; this notices the pointer leaving the toolbar from a gap.
    if (event.type === 'pointerover' && !aiming) hints.hoverTarget(target);
  }
  function popupKeydown(event: KeyboardEvent) {
    if (event.key !== 'Escape' || !popup) return;
    event.preventDefault();
    event.stopPropagation();
    closePopup();
  }
  function focusMoved(next: Element | null) {
    if (!popup || !next) return;
    if (!hostElement.contains(next) || (popup === 'tools' && !next.closest('.tool-slot, .toolbar-popup'))) closePopup();
  }
  // A choice removes its popup, so the focus it held goes back to the popup's button.
  let returningFocus = false;
  function finishPopup(trigger: string) {
    if (popupElement?.contains(document.activeElement)) {
      returningFocus = true;
      bar.querySelector<HTMLElement>(trigger)?.focus();
      returningFocus = false;
    }
    closePopup();
  }
  function pickTool(tool: Tool) {
    if (popup === 'tools') finishPopup('.tool-slot');
    return choose(tool);
  }
  function pickColor(patch: Partial<Preferences>) {
    if (popup === 'colors') finishPopup('.color-trigger');
    return change(patch);
  }
  $effect(() => { if (!compact || !expanded || session.mode !== 'draw') closePopup(); });
  // The shared tooltip goes beyond an open popup instead of covering it.
  let popupExtent = $state(0);
  $effect(() => {
    const node = popupElement;
    popupExtent = node ? (vertical ? node.offsetWidth : node.offsetHeight) + (popup === 'stroke' ? 10 : 6) : 0;
    tick().then(hints.position);
  });
</script>

{#snippet toolButton(tool: (typeof tools)[number])}
  <button class="icon-button tool" class:active={isActive(tool.id)} onclick={() => pickTool(tool.id)} use:hint={toolHint(tool)} aria-label={t(tool.name)} aria-pressed={isActive(tool.id)}><tool.icon size={19} strokeWidth={1.8} fill={iconFill(tool.id)}/></button>
{/snippet}
{#snippet captureButton()}
  {#if oncapture}<button class="icon-button tool" class:active={selectingCapture} aria-pressed={selectingCapture} aria-label={t('Screenshot')} onclick={oncapture} use:hint={{ label: t('Screenshot'), key: keyLabel(keybindings, 'capture'), description: t('Drag to select or replace the capture area') }}><Scan size={19} strokeWidth={1.8}/></button>{/if}
{/snippet}
{#snippet colorChoices()}
  <button class="icon-button color-choice" class:active={colorMode === 'rainbow'} aria-pressed={colorMode === 'rainbow'} use:hint={{ label: t('Rainbow'), key: keyLabel(keybindings, 'color-rainbow'), description: t('Changes as you draw') }} aria-label={t('Rainbow')} onclick={() => pickColor({ colorMode: 'rainbow' })}><span class="color-dot" style:background={rainbowPreview(session.preferences.rainbowColors)}></span></button>
  <button class="icon-button color-choice" class:active={colorMode === 'cycle'} aria-pressed={colorMode === 'cycle'} use:hint={{ label: t('Shifting colors'), key: keyLabel(keybindings, 'color-cycle'), description: t('A new color for each shape') }} aria-label={t('Shifting colors: a new color for each shape')} onclick={() => pickColor({ colorMode: 'cycle' })}><span class="color-dot" style:background={cyclePreview} aria-hidden="true"></span></button>
  {#each colors as { color, name, command }}
    <button class="icon-button color-choice" class:active={colorMode === 'solid' && sameColor(session.preferences.color, color)} aria-pressed={colorMode === 'solid' && sameColor(session.preferences.color, color)} use:hint={{ label: name, key: keyLabel(keybindings, command) }} aria-label={name} onclick={() => pickColor({ color, colorMode: 'solid' })}><span class="color-dot" style:background={color}></span></button>
  {/each}
{/snippet}
{#snippet clearButton()}
  <button class="icon-button" disabled={selectingCapture} onclick={() => run('clear')} use:hint={{ label: t('Clear this display') }} aria-label={t('Clear this display')}><Trash2 size={17}/></button>
{/snippet}

<svelte:window onresize={hints.position} onblur={() => { hints.blur(); closePopup(); }} onpointermove={event => { measure(event); pointerEvent(event); }} onpointerover={pointerEvent} onmouseout={event => { if (event.relatedTarget) return; if (host !== 'window') near = false; trackPointer(null); hints.hoverTarget(null); }} />
<div bind:this={hostElement} class="toolbar-host" class:compact class:vertical class:left={placement === 'left'} class:right={placement === 'right'} class:collapsed={!expanded} class:concealed={session.mode === 'hidden'} style:--popup-extent={popupExtent ? `${popupExtent}px` : undefined} onfocusin={() => focused = true} onfocusout={event => { focused = event.currentTarget.contains(event.relatedTarget as Node); focusMoved(event.relatedTarget as Element | null); }}>
  <button class="pill" tabindex="-1" aria-hidden={expanded} title={t('Show toolbar')} onclick={() => { near = true; expanded = true; }} onpointerenter={() => near = true}></button>
  {#if errors.message}
    <div class="error-banner" role="alert"><span>{errors.message}</span><button aria-label={t('Dismiss error')} onclick={errors.dismiss}><X size={14}/></button></div>
  {/if}
  {#if hints.tip && !errors.message}
    <div bind:this={tooltip} id="toolbar-tooltip" class="toolbar-tooltip" class:ready={hints.ready} role="tooltip"
      style:left={!vertical ? `${hints.offset}px` : undefined} style:top={vertical ? `${hints.offset}px` : undefined}
      onpointerenter={hints.keepOpen} onpointerleave={hints.hideSoon}>
      <div class="tooltip-heading"><span>{hints.tip.label}</span>{#if hints.tip.key}<kbd>{hints.tip.key}</kbd>{/if}</div>
      {#if hints.tip.description}<div class="tooltip-description">{hints.tip.description}</div>{/if}
    </div>
  {/if}
  <!-- svelte-ignore a11y_interactive_supports_focus (Escape closes a popup; the buttons inside take the focus) -->
  <div class="toolbar" bind:this={bar} onscroll={hints.dismiss} onkeydown={popupKeydown} role="toolbar" aria-label={t('Annotation tools')} aria-orientation={vertical ? 'vertical' : 'horizontal'}>
    {#if compact}
    <button class="icon-button tool tool-slot" class:active={isActive(slot.id)} onclick={() => choose(slot.id)} onfocus={event => { if (!returningFocus && event.currentTarget.matches(':focus-visible')) openPopup('tools'); }} use:hint={toolHint(slot)} aria-label={t(slot.name)} aria-pressed={isActive(slot.id)} aria-haspopup="true" aria-expanded={popup === 'tools'}><slot.icon size={19} strokeWidth={1.8} fill={iconFill(slot.id)}/></button>
    {#if popup === 'tools'}
      <div bind:this={popupElement} class="toolbar-popup tools-popup" role="group" aria-label={t('Drawing tools')}>{#each drawingTools as tool}{@render toolButton(tool)}{/each}</div>
    {/if}
    {@render captureButton()}
    {@render toolButton(eraser)}
    <div class="divider"></div>
    <button class="icon-button color-trigger" class:active={popup === 'colors'} onclick={() => togglePopup('colors')} use:hint={{ label: t('Color: {color}', { color: activeColor.name }) }} aria-label={t('Color: {color}', { color: activeColor.name })} aria-haspopup="true" aria-expanded={popup === 'colors'}><span class="color-dot" style:background={activeColor.preview} aria-hidden="true"></span></button>
    {#if popup === 'colors'}
      <div bind:this={popupElement} class="toolbar-popup colors-popup" role="group" aria-label={t('Drawing color')}>{@render colorChoices()}</div>
    {/if}
    <button class="icon-button stroke-trigger" class:active={popup === 'stroke'} onclick={() => togglePopup('stroke')} use:hint={{ label: t('Stroke settings') }} aria-label={t('Stroke settings')} aria-haspopup="true" aria-expanded={popup === 'stroke'}><SlidersHorizontal size={18} strokeWidth={1.8}/></button>
    {#if popup === 'stroke'}
      <div bind:this={popupElement} class="toolbar-popup stroke-panel">
        <div class="stroke-section">
          <div class="stroke-heading" id="{headingId}-size">{t('Stroke size')}</div>
          <div class="segments" role="group" aria-labelledby="{headingId}-size">
            {#each STROKE_SIZES as option}<button class="segment size-option" class:active={size === option} aria-pressed={size === option} onclick={() => change({ size: option })}><span class="size-preview" style:height={`${strokeWidth(option)}px`} style:border-radius={`${strokeWidth(option) / 2}px`} aria-hidden="true"></span><span>{t(STROKE_SIZE_NAMES[option])}</span></button>{/each}
          </div>
        </div>
        {#if host !== 'capture'}
        <div class="stroke-section">
          <div class="stroke-heading" id="{headingId}-fade">{t('Auto-fade')}</div>
          <div class="segments" role="group" aria-labelledby="{headingId}-fade">
            {#each AUTO_FADE_OPTIONS as seconds}<button class="segment fade-option" class:active={fadeSeconds === seconds} aria-pressed={fadeSeconds === seconds} onclick={() => change({ autoFadeSeconds: seconds })}>{fadeOptionLabel(seconds)}</button>{/each}
          </div>
        </div>
        {/if}
      </div>
    {/if}
    {@render clearButton()}
    {:else}
    <div class="tool-row">
    <div class="tool-group">{#each tools as tool}{@render toolButton(tool)}{/each}
      {@render captureButton()}
    </div>
    <div class="divider"></div>
    <div class="toolbar-colors" role="group" aria-label={t('Drawing color')}>{@render colorChoices()}</div>
    <div class="divider"></div>
    <button class="icon-button" onclick={() => change({ size: nextSize })} use:hint={{ label: t('Size: {size}', { size: t(STROKE_SIZE_NAMES[size]) }), key: sizeKeys, description: t('Click for {choice}', { choice: t(STROKE_SIZE_NAMES[nextSize]) }) }} aria-label={t('Size: {size}. Switch to {next}', { size: t(STROKE_SIZE_NAMES[size]), next: t(STROKE_SIZE_NAMES[nextSize]) })}>
      <span class="size-sample" style:height={`${strokeWidth(size)}px`} aria-hidden="true"></span>
    </button>
    {#if host !== 'capture'}<button class="icon-button fade-button" class:active={fadeSeconds !== 0} onclick={() => change({ autoFadeSeconds: nextFade })} use:hint={{ label: t('Auto-fade: {value}', { value: fadeLabel(fadeSeconds) }), description: t('Click for {choice}', { choice: fadeLabel(nextFade) }) }} aria-label={t('Auto-fade: {value}. Switch to {next}', { value: fadeLabel(fadeSeconds), next: fadeLabel(nextFade) })}>
      {#if fadeSeconds === 0}<InfinityIcon size={19}/>{:else}<span>{fadeSpan(fadeSeconds)}</span>{/if}
    </button>
    {:else}
      <span class="icon-button fade-spacer" aria-hidden="true"></span>
    {/if}
    <button class="icon-button" disabled={!history?.canUndo} onclick={() => run('undo')} use:hint={{ label: history?.canUndo ? t('Undo') : t('Nothing to undo'), key: keyLabel(keybindings, 'undo') }} aria-label={t('Undo')}><Undo2 size={18}/></button>
    <button class="icon-button" disabled={!history?.canRedo} onclick={() => run('redo')} use:hint={{ label: history?.canRedo ? t('Redo') : t('Nothing to redo'), key: keyLabel(keybindings, 'redo') }} aria-label={t('Redo')}><Redo2 size={18}/></button>
    {@render clearButton()}
    </div>
    {/if}

  </div>
</div>

<style>
  .toolbar-tooltip { position: absolute; bottom: calc(100% + 8px + var(--popup-extent, 0px)); z-index: 30; width: max-content; max-width: min(280px, calc(100vw - 24px)); padding: 9px 11px; border: 1px solid var(--gb-border); border-radius: 9px; background: var(--gb-surface); color: var(--gb-text); box-shadow: 0 3px 10px var(--gb-shadow); font-size: 12px; line-height: 1.4; visibility: hidden; }
  .toolbar-tooltip.ready { visibility: visible; }
  .tooltip-heading { display: flex; align-items: center; justify-content: space-between; gap: 16px; font-weight: 500; }
  .tooltip-heading kbd { flex-shrink: 0; font-weight: 400; }
  .tooltip-description { margin-top: 4px; font-size: 11px; color: var(--gb-muted); }
  .vertical .toolbar-tooltip { left: calc(100% + 10px + var(--popup-extent, 0px)); bottom: auto; }
  .right .toolbar-tooltip { left: auto; right: calc(100% + 10px + var(--popup-extent, 0px)); }
</style>
