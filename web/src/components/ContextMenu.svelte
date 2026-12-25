<script lang="ts">
  // Grows from the corner nearest the pointer, flips at screen edges.
  // Mouse-opened: nothing highlighted. Keyboard-opened: first item highlighted.
  import { tick } from 'svelte';
  import { Check } from '@lucide/svelte';
  import { menu, closeMenu } from '../lib/layers.svelte';
  import { pop } from '../lib/motion';

  let el = $state<HTMLDivElement>();
  let on = $state(-1);
  let left = $state(0);
  let top = $state(0);
  let origin = $state('left top');

  const next = (i: number, d: number) => {
    const n = menu.items.length;
    for (let k = 0; k < n; k++) {
      i = (i + d + n) % n;
      const m = menu.items[i];
      if (!m.sep && !m.disabled) return i;
    }
    return -1;
  };

  $effect(() => {
    if (!menu.open) return;
    on = menu.fromKey ? next(-1, 1) : -1;
    place();
  });

  async function place() {
    await tick();
    if (!el) return;
    const w = el.offsetWidth;
    const h = el.offsetHeight;
    let x = menu.alignRight ? menu.x - w : menu.x;
    let y = menu.y;
    let ox = menu.alignRight ? 'right' : 'left';
    let oy = 'top';
    if (x + w > innerWidth - 8) { x = Math.max(8, (menu.flipX ?? menu.x) - w); ox = 'right'; }
    if (x < 8) { x = 8; ox = 'left'; }
    if (y + h > innerHeight - 8) { y = Math.max(8, (menu.flipY ?? menu.y) - h); oy = 'bottom'; }
    left = x;
    top = y;
    origin = `${ox} ${oy}`;
    el.focus({ preventScroll: true });
  }

  function run(i: number) {
    const m = menu.items[i];
    if (!m || m.disabled || m.sep) return;
    if (!m.check) closeMenu();
    m.run?.();
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); closeMenu(); }
    else if (e.key === 'ArrowDown') { e.preventDefault(); on = next(on, 1); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); on = next(on < 0 ? 0 : on, -1); }
    else if (e.key === 'Home') { e.preventDefault(); on = next(-1, 1); }
    else if (e.key === 'End') { e.preventDefault(); on = next(0, -1); }
    else if ((e.key === 'Enter' || e.key === ' ') && on >= 0) { e.preventDefault(); run(on); }
    else if (e.key === 'Tab') { e.preventDefault(); closeMenu(); }
  }
  function outside(e: PointerEvent) {
    if (menu.open && el && !el.contains(e.target as Node)) closeMenu();
  }
</script>

<svelte:window onpointerdowncapture={outside} onresize={() => menu.open && closeMenu()} onblur={() => menu.open && closeMenu()} />

{#if menu.open}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
  <div bind:this={el} class="menu card" role="menu" tabindex="-1" style:left="{left}px" style:top="{top}px" style:transform-origin={origin}
    in:pop out:pop={{ out: true }} onkeydown={key} onpointerleave={() => (on = -1)} oncontextmenu={(e) => e.preventDefault()}>
    {#each menu.items as m, i (i)}
      {#if m.sep}<div class="msep" role="separator"></div>
      {:else}
        <button class="mi" class:two={!!m.why} class:on={on === i} class:danger={m.danger} role={m.check ? 'menuitemcheckbox' : 'menuitem'} aria-checked={m.check?.()} disabled={m.disabled} tabindex="-1"
          onpointermove={() => (on = m.disabled ? -1 : i)} onclick={() => run(i)}>
          {#if m.check}<span class="box" class:yes={m.check()}>{#if m.check()}<Check size={12} strokeWidth={3} />{/if}</span>{/if}
          {#if m.icon}<m.icon size={16} strokeWidth={1.75} />{/if}
          <span class="grow">{m.label}{#if m.why}<span class="why">{m.why}</span>{/if}</span>
          {#if m.on}<Check size={16} strokeWidth={2} />{/if}
          {#if m.note}<span class="note">{m.note}</span>{/if}
          {#if m.kbd && !m.disabled}<kbd>{m.kbd}</kbd>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .menu { position: fixed; z-index: 60; min-width: 220px; max-width: 320px; padding: 4px; }
  .menu { max-height: calc(100dvh - 16px); overflow: auto; }
  @media (pointer: coarse) { .menu :global(.mi) { min-height: 44px; } }
  .box { width: 16px; height: 16px; flex: none; display: grid; place-items: center; border: 1.5px solid var(--text3); border-radius: var(--r1); }
  .box.yes { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .note { color: var(--text3); font-size: 12.5px; }
  .msep { height: 1px; background: var(--line2); margin: 4px 2px; }
</style>
