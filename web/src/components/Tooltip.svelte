<script lang="ts">
  // One tooltip for the whole app, driven by data-tip / data-kbd attributes.
  // - First tooltip waits 500 ms, so a passing mouse never triggers one.
  // - While one is open (or just closed), the next shows instantly: scanning a toolbar flows.
  // - Truncated text (.trunc) gets its full text as a tooltip, but only when it is actually cut.
  // - Inside [data-tip-side="right"] (the icon-only rail) it opens beside the target, flipping left if there is no room.
  // - Touch is ignored (a tap would leave a stuck tooltip); keys, clicks and scroll hide it.
  import { onMount, tick } from 'svelte';

  let el: HTMLDivElement;
  let text = $state('');
  let kbd = $state('');
  let open = $state(false);
  let instant = $state(false);
  let x = $state(0);
  let y = $state(0);
  let side = $state(false);

  onMount(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let target: HTMLElement | null = null;
    let lastHide = 0;

    async function show(t: HTMLElement) {
      if (!t.isConnected || !t.dataset.tip) return;
      target = t;
      text = t.dataset.tip;
      kbd = t.dataset.kbd ?? '';
      instant = Date.now() - lastHide < 600;
      await tick();
      const r = t.getBoundingClientRect();
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      side = t.closest('[data-tip-side]')?.getAttribute('data-tip-side') === 'right';
      if (side) {
        x = r.right + 8 + w > innerWidth - 8 ? r.left - w - 8 : r.right + 8;
        y = Math.max(8, Math.min(innerHeight - h - 8, r.top + r.height / 2 - h / 2));
      } else {
        x = Math.max(8, Math.min(innerWidth - w - 8, r.left + r.width / 2 - w / 2));
        y = r.bottom + 6 + h > innerHeight - 8 ? r.top - h - 6 : r.bottom + 6;
      }
      open = true;
    }
    function hide() {
      clearTimeout(timer);
      if (target) lastHide = Date.now();
      target = null;
      open = false;
    }
    function over(e: PointerEvent) {
      if (e.pointerType === 'touch') return;
      let t = (e.target as Element).closest?.('[data-tip], .trunc') as HTMLElement | null;
      if (t && !t.dataset.tip && t.classList.contains('trunc')) {
        if (t.scrollWidth <= t.clientWidth) t = null;
        else {
          t.dataset.tip = t.textContent ?? '';
          t.dataset.autotip = '1';
        }
      }
      if (t === target) return;
      clearTimeout(timer);
      const warm = !!target || Date.now() - lastHide < 600;
      if (target) {
        if (target.dataset.autotip) delete target.dataset.tip, delete target.dataset.autotip;
        lastHide = Date.now();
        target = null;
        open = false;
      }
      if (!t) return;
      const next = t;
      timer = setTimeout(() => show(next), warm ? 0 : 500);
    }
    function leaveWindow(e: PointerEvent) {
      if (!e.relatedTarget) hide();
    }
    document.addEventListener('pointerover', over);
    document.addEventListener('pointerout', leaveWindow);
    addEventListener('pointerdown', hide, true);
    addEventListener('keydown', hide, true);
    addEventListener('scroll', hide, true);
    addEventListener('blur', hide);
    return () => {
      document.removeEventListener('pointerover', over);
      document.removeEventListener('pointerout', leaveWindow);
      removeEventListener('pointerdown', hide, true);
      removeEventListener('keydown', hide, true);
      removeEventListener('scroll', hide, true);
      removeEventListener('blur', hide);
    };
  });
</script>

<div bind:this={el} class="tip" class:open class:instant class:side role="tooltip" style:left="{x}px" style:top="{y}px" aria-hidden={!open}>
  <span>{text}</span>
  {#if kbd}<kbd>{kbd}</kbd>{/if}
</div>

<style>
  .tip {
    position: fixed; z-index: 90; pointer-events: none; padding: 6px 8px; border-radius: var(--r2);
    background: var(--text); color: var(--surface); font-size: 12.5px; max-width: 320px;
    display: flex; gap: 8px; align-items: center; overflow-wrap: anywhere;
    opacity: 0; transform: translateY(2px); transition: opacity 80ms, transform 80ms;
  }
  .tip.side { transform: translateX(-2px); }
  .tip.open { opacity: 1; transform: none; transition: opacity 120ms cubic-bezier(.2,.8,.2,1), transform 120ms cubic-bezier(.2,.8,.2,1); }
  .tip.instant { transition: none; }
  kbd { background: transparent; color: inherit; border-color: currentColor; opacity: 0.7; flex: none; }
</style>
