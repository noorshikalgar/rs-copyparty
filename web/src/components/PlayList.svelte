<script lang="ts">
  // The playing list: click to play, drag to change the order. Beside the big video (`big`, with pictures) and in the
  // small player. Fingers drag by the handle, so the list still scrolls; the mouse drags the whole row.
  // Keys: up and down walk the list, Alt with them moves the row.
  import { tick } from 'svelte';
  import { GripVertical, Play, Film, Music, X } from '@lucide/svelte';
  import type { Track } from '../lib/layers.svelte';
  import { hasThumb, thumbUrl } from '../lib/api';
  import { app } from '../lib/state.svelte';

  let { list, current, big = false, onPick, onOrder, onRemove }: {
    list: Track[]; current: string; big?: boolean;
    onPick: (t: Track) => void; onOrder: (list: Track[]) => void; onRemove?: (t: Track) => void;
  } = $props();
  let ul = $state<HTMLUListElement>();
  let said = $state('');
  let broken = $state<Record<string, boolean>>({});
  const plain = (n: string) => n.replace(/\.[^.]+$/, '');

  /** Rows don't move in the page while dragging, they are only shifted: a finger would lose the row otherwise. */
  let drag = $state<{ from: number; to: number; dy: number; h: number } | null>(null);
  let moved = false;
  function down(e: PointerEvent, i: number) {
    moved = false;
    const at = e.target as Element;
    if (e.button || list.length < 2 || at.closest('.rm') || (e.pointerType !== 'mouse' && !at.closest('.grip'))) return;
    const h = (e.currentTarget as HTMLElement).offsetHeight;
    const y0 = e.clientY, top0 = ul!.scrollTop;
    let y = y0, frame = 0;
    const place = () => {
      const dy = Math.max(-i * h, Math.min((list.length - 1 - i) * h, y - y0 + ul!.scrollTop - top0));
      drag = { from: i, to: i + Math.round(dy / h), dy, h };
    };
    // Near an edge the list goes on by itself.
    const roll = () => {
      const r = ul!.getBoundingClientRect();
      const by = y < r.top + 28 ? -6 : y > r.bottom - 28 ? 6 : 0;
      if (by) {
        ul!.scrollTop += by;
        place();
      }
      frame = requestAnimationFrame(roll);
    };
    const move = (m: PointerEvent) => {
      if (m.pointerId !== e.pointerId) return;
      y = m.clientY;
      if (!drag) {
        if (Math.abs(y - y0) < 5) return;
        moved = true;
        frame = requestAnimationFrame(roll);
      }
      place();
    };
    const end = (keep: boolean) => {
      cancelAnimationFrame(frame);
      removeEventListener('pointermove', move);
      removeEventListener('pointerup', done);
      removeEventListener('pointercancel', stop);
      removeEventListener('keydown', esc, true);
      const d = drag;
      drag = null;
      if (keep && d && d.to !== d.from) put(d.from, d.to);
    };
    const done = (m: PointerEvent) => m.pointerId === e.pointerId && end(true);
    const stop = () => end(false);
    const esc = (k: KeyboardEvent) => {
      if (k.key !== 'Escape' || !drag) return;
      k.preventDefault();
      k.stopPropagation();
      end(false);
    };
    addEventListener('pointermove', move);
    addEventListener('pointerup', done);
    addEventListener('pointercancel', stop);
    addEventListener('keydown', esc, true);
  }
  function put(from: number, to: number) {
    const next = [...list];
    next.splice(to, 0, ...next.splice(from, 1));
    said = `${plain(next[to].name)}: ${to + 1} of ${next.length}`;
    onOrder(next);
  }
  const shift = (i: number) => {
    if (!drag) return undefined;
    if (i === drag.from) return `translateY(${drag.dy}px)`;
    if (i > drag.from && i <= drag.to) return `translateY(${-drag.h}px)`;
    if (i < drag.from && i >= drag.to) return `translateY(${drag.h}px)`;
    return 'none';
  };
  async function key(e: KeyboardEvent, i: number) {
    const by = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0;
    if (!by || e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    e.stopPropagation();
    const to = i + by;
    if (to < 0 || to >= list.length) return;
    if (e.altKey) {
      put(i, to);
      await tick();
    }
    ul?.querySelectorAll<HTMLElement>('.pick')[to]?.focus();
  }

  // What plays stays in sight. Only the list scrolls, never the page around it.
  $effect(() => {
    void current;
    const li = ul?.querySelector<HTMLElement>('.now');
    if (!ul || !li) return;
    const y = li.offsetTop - ul.offsetTop;
    if (y < ul.scrollTop || y + li.offsetHeight > ul.scrollTop + ul.clientHeight) ul.scrollTop = y - (ul.clientHeight - li.offsetHeight) / 2;
  });
</script>

<ul bind:this={ul} class:big class:dragging={!!drag} aria-label="Playing list">
  {#each list as q, i (q.path)}
    {@const now = q.path === current}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (the keyboard has Alt with the arrows) -->
    <li class:now class:me={drag?.from === i} style:transform={shift(i)} onpointerdown={(e) => down(e, i)}>
      <span class="grip" aria-hidden="true" data-tip="Drag to change the order" data-kbd="Alt ↑ ↓"><GripVertical size={16} /></span>
      <button class="pick" onclick={() => !moved && onPick(q)} onkeydown={(e) => key(e, i)} aria-current={now || undefined} data-tip={q.name}>
        {#if big}
          <span class="pic">
            {#if q.video && !broken[q.path] && hasThumb('video', q.name, app.info)}<img src={thumbUrl(q.path, 320)} alt="" loading="lazy" draggable="false" onerror={() => (broken[q.path] = true)} />
            {:else if q.video}<Film size={16} />{:else}<Music size={16} />{/if}
            {#if now}<i><Play size={14} fill="currentColor" /></i>{/if}
          </span>
        {:else if now}<Play size={14} />{:else if q.video}<Film size={14} />{:else}<Music size={14} />{/if}
        <!-- Names of episodes are one long word: break them at the dots. -->
        <span class="nm">{#each plain(q.name).split(/(?<=[._-])/) as part, k (k)}{part}<wbr />{/each}</span>
      </button>
      {#if onRemove && !(big && now)}<button class="btn sm rm" onclick={() => onRemove(q)} data-tip="Take off the list" aria-label="Take {q.name} off the list"><X size={14} /></button>{/if}
    </li>
  {/each}
</ul>
<span class="sr" role="status">{said}</span>

<style>
  ul { list-style: none; margin: 0; padding: 0; max-height: min(240px, 30vh); overflow: auto; overscroll-behavior: contain; user-select: none; }
  ul.big { max-height: none; min-height: 0; flex: 1; }
  li { display: flex; align-items: center; height: 32px; border-radius: var(--r2); color: var(--text2); position: relative; }
  .big li { height: 60px; }
  li:hover { background: var(--hover); }
  li.now { background: var(--accent-soft); color: var(--text); }
  .grip { flex: none; align-self: stretch; width: 24px; display: grid; place-items: center; color: var(--text3); cursor: grab; touch-action: none; }
  li:hover .grip { color: var(--text2); }
  .dragging, .dragging .grip, .dragging .pick { cursor: grabbing; }
  .dragging li { transition: transform 0.14s ease-out; }
  .dragging li:not(.me, .now):hover { background: none; }
  .dragging li.me { transition: none; z-index: 1; background: var(--raise); color: var(--text); box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35), 0 0 0 1px var(--accent); }
  .pick { flex: 1; min-width: 0; height: 100%; display: flex; align-items: center; gap: 8px; padding: 0 8px 0 0; font-size: 13px; text-align: left; cursor: pointer; color: inherit; border-radius: var(--r2); }
  .big .pick { gap: 12px; }
  .pick:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .pick > :global(svg) { flex: none; color: var(--text3); }
  .now .pick > :global(svg) { color: var(--accent); }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .big .nm { white-space: normal; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; line-height: 1.4; }
  .now .nm { font-weight: 600; }
  .pic { flex: none; position: relative; width: 80px; height: 45px; border-radius: var(--r1); overflow: hidden; background: var(--raise); display: grid; place-items: center; color: var(--text3); }
  .pic img { width: 100%; height: 100%; object-fit: cover; }
  .pic i { position: absolute; inset: 0; display: grid; place-items: center; background: rgba(0, 0, 0, 0.5); color: #fff; }
  .rm { flex: none; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  @media (max-width: 760px) {
    li { height: 44px; }
    .grip { width: 36px; }
    .rm { min-width: 44px; height: 44px; }
  }
  @media (prefers-reduced-motion: reduce) { .dragging li { transition: none; } }
</style>
