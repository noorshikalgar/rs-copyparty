<script lang="ts">
  import { X, Undo2, Info } from '@lucide/svelte';
  import { toasts, dismiss, type Toast } from '../lib/layers.svelte';
  import { uploads } from '../lib/upload.svelte';
  import { pop } from '../lib/motion';

  // Each toast owns a timer that pauses while hovered, so it never vanishes mid-read.
  function life(node: HTMLElement, t: Toast) {
    if (t.progress != null) return;
    const bar = node.querySelector('.life') as HTMLElement;
    let left = t.ms;
    let start = 0;
    let timer: ReturnType<typeof setTimeout>;
    const run = () => {
      start = Date.now();
      timer = setTimeout(() => dismiss(t.id), left);
      bar.style.transition = `transform ${left}ms linear`;
      bar.style.transform = 'scaleX(0)';
    };
    const pause = () => {
      clearTimeout(timer);
      left = Math.max(400, left - (Date.now() - start));
      const w = bar.getBoundingClientRect().width / node.getBoundingClientRect().width;
      bar.style.transition = 'none';
      bar.style.transform = `scaleX(${w})`;
    };
    bar.style.transform = 'scaleX(1)';
    requestAnimationFrame(() => requestAnimationFrame(run));
    node.addEventListener('pointerenter', pause);
    node.addEventListener('pointerleave', run);
    return { destroy: () => clearTimeout(timer) };
  }
</script>

<div class="toasts" class:up={uploads.jobs.length > 0} aria-live="polite">
  {#each toasts as t (t.id)}
    {@const Icon = t.icon ?? Info}
    <div class="toast card {t.kind ?? ''}" role="status" use:life={t} in:pop={{ y: 8, scale: 1 }} out:pop={{ out: true, scale: 1 }}>
      <span class="ic"><Icon size={16} strokeWidth={1.75} /></span>
      <span class="msg">{t.msg}</span>
      {#if t.action}
        <button class="btn" onclick={() => { t.action!.run(); dismiss(t.id); }}>{#if t.action.label === 'Undo'}<Undo2 size={16} />{/if}{t.action.label}{#if t.action.kbd}<kbd>{t.action.kbd}</kbd>{/if}</button>
      {/if}
      <button class="btn sm" onclick={() => dismiss(t.id)} aria-label="Dismiss" data-tip="Dismiss"><X size={16} /></button>
      <i class="life" class:prog={t.progress != null} style:transform={t.progress != null ? `scaleX(${t.progress})` : undefined}></i>
    </div>
  {/each}
</div>

<style>
  .toasts { position: fixed; left: 50%; bottom: 52px; transform: translateX(-50%); display: flex; flex-direction: column; gap: 8px; align-items: center; z-index: 65; pointer-events: none; }
  @media (max-width: 760px) { .toasts { bottom: calc(52px + var(--dock, 0px)); } }
  /* The list of uploads sits at the bottom too: make room on narrow screens. */
  @media (max-width: 1080px) { .up { bottom: auto; top: 64px; } }
  .toast { pointer-events: auto; display: flex; align-items: center; gap: 10px; padding: 6px 6px 6px 12px; min-width: 300px; max-width: min(560px, calc(100vw - 32px)); position: relative; overflow: hidden; }
  .ic { display: flex; color: var(--text2); }
  .ok .ic { color: var(--ok); }
  .warn .ic { color: var(--warn); }
  .msg { flex: 1; }
  .life { position: absolute; left: 0; bottom: 0; height: 2px; width: 100%; background: var(--text3); transform-origin: left; }
  .life.prog { background: var(--accent); transition: transform 0.3s; }
</style>
