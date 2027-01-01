<script lang="ts">
  import { Infinity as InfinityIcon, Redo2, Scan, SlidersHorizontal, Trash2, Undo2 } from '@lucide/svelte';
  import { DEFAULT_SWATCHES, rainbowPreview, shiftingPreview } from './lib/swatches';
  import { TOOL_SHORTCUTS } from './lib/shortcuts';
  import { TOOL_ICONS } from './lib/tool-icons';
  /** A still picture of the toolbar with the arrow and rainbow selected, for pages that show Glassboard. Needs toolbar.css. */
  let { compact = false }: { compact?: boolean } = $props();
  const tools = TOOL_SHORTCUTS.map(({ id }) => ({ id, icon: TOOL_ICONS[id] }));
  const dots = [rainbowPreview(), shiftingPreview(), ...DEFAULT_SWATCHES.map(({ color }) => color)];
</script>

<div class="toolbar-host preview" class:compact aria-hidden="true">
  <div class="toolbar">
    {#if compact}
      <span class="icon-button active"><TOOL_ICONS.arrow size={19} strokeWidth={1.8}/></span>
      <span class="icon-button"><Scan size={19} strokeWidth={1.8}/></span>
      <span class="icon-button"><TOOL_ICONS.eraser size={19} strokeWidth={1.8}/></span>
      <span class="divider"></span>
      <span class="icon-button"><span class="color-dot" style:background={dots[0]}></span></span>
      <span class="icon-button"><SlidersHorizontal size={18} strokeWidth={1.8}/></span>
      <span class="icon-button"><Trash2 size={17}/></span>
    {:else}
      <div class="tool-row">
        <div class="tool-group">
          {#each tools as tool}<span class="icon-button" class:active={tool.id === 'arrow'}><tool.icon size={19} strokeWidth={1.8}/></span>{/each}
          <span class="icon-button"><Scan size={19} strokeWidth={1.8}/></span>
        </div>
        <span class="divider"></span>
        <div class="toolbar-colors">
          {#each dots as background, index}<span class="icon-button color-choice" class:active={index === 0}><span class="color-dot" style:background={background}></span></span>{/each}
        </div>
        <span class="divider"></span>
        <span class="icon-button"><span class="size-sample"></span></span>
        <span class="icon-button"><InfinityIcon size={19}/></span>
        <span class="icon-button unavailable"><Undo2 size={18}/></span>
        <span class="icon-button unavailable"><Redo2 size={18}/></span>
        <span class="icon-button"><Trash2 size={17}/></span>
      </div>
    {/if}
  </div>
</div>

<style>
  /* The real toolbar is fixed to a screen edge; the picture sits wherever the page puts it. */
  .toolbar-host.preview { position: static; transform: none; }
  .size-sample { height: 4px; }
  /* toolbar.css styles real buttons a little differently from these spans; match the buttons. */
  .icon-button:not(.active) { color: inherit; }
  .unavailable { opacity: .45; }
</style>
