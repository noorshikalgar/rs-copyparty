<script lang="ts">
  // One picture, as large as fits. Wheel, pinch, + and − zoom around the point you aim at; drag moves; double-click
  // jumps between "fit" and real size. On touch, while it fits: swipe sideways for the next file, down to close.
  import { onMount } from 'svelte';
  import { Minus, Plus } from '@lucide/svelte';
  import { app } from '../lib/state.svelte';
  import { thumbUrl, hasThumb, fileUrl, join } from '../lib/api';
  import { kind, needsServerImage } from '../lib/format';
  import { useView, type ViewFile } from './bar.svelte';

  let { file, onStep, onClose, onFail }: { file: ViewFile; onStep: (d: number) => void; onClose: () => void; onFail: () => void } = $props();

  let stage = $state<HTMLDivElement>();
  let w = $state(0);
  let h = $state(0);
  let nw = $state(0);
  let nh = $state(0);
  /** Real pixels to screen pixels; null = fit. */
  let zoom = $state<number | null>(null);
  let x = $state(0);
  let y = $state(0);
  let drag = $state(false);
  let swipe = $state({ x: 0, y: 0 });

  const served = $derived(!!file.path && needsServerImage(file.name) && hasThumb('image', file.name, app.info));
  const src = $derived(served ? thumbUrl(file.path, 2048, file.modified) : file.url);
  // Big photos show their small version at once, and get sharp when the whole file is here.
  const soft = $derived(file.path && !served && file.size > 1_500_000 && hasThumb('image', file.name, app.info) ? thumbUrl(file.path, 640, file.modified) : '');

  const fit = $derived(nw && w ? Math.min(1, w / nw, h / nh) : 1);
  const z = $derived(zoom ?? fit);
  const max = $derived(Math.max(8, fit * 8));
  const big = $derived(nw * z > w + 1 || nh * z > h + 1);

  /** Never dragged further than its edge, and centred when it is smaller than the window. */
  const hold = (v: number, size: number, room: number) => (size <= room ? 0 : Math.max((room - size) / 2, Math.min((size - room) / 2, v)));
  function zoomTo(next: number, px = w / 2, py = h / 2) {
    const n = Math.max(Math.min(fit, 1), Math.min(max, next));
    // The point under the mouse stays where it is.
    const cx = px - w / 2 - x;
    const cy = py - h / 2 - y;
    x = hold(x + cx - (cx * n) / z, nw * n, w);
    y = hold(y + cy - (cy * n) / z, nh * n, h);
    zoom = Math.abs(n - fit) < 0.001 ? null : n;
  }
  const point = (e: { clientX: number; clientY: number }) => {
    const r = stage!.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top] as const;
  };
  function toggle(e?: MouseEvent) {
    if (zoom !== null) return zoomTo(fit);
    // A picture that already shows in full size gets a closer look instead.
    zoomTo(fit < 0.95 ? 1 : 2.5, ...(e ? point(e) : []));
  }

  function wheel(e: WheelEvent) {
    e.preventDefault();
    if (!nw) return;
    const px = e.deltaMode === 1 ? e.deltaY * 32 : e.deltaY;
    zoomTo(z * Math.exp(-Math.max(-120, Math.min(120, px)) * (e.ctrlKey ? 0.01 : 0.0022)), ...point(e));
  }

  const down = new Map<number, [number, number]>();
  let pinch = 0;
  let moved = 0;
  let lastTap = 0;
  const gap = () => {
    const [a, b] = [...down.values()];
    return Math.hypot(a[0] - b[0], a[1] - b[1]);
  };
  function pdown(e: PointerEvent) {
    if (e.button !== 0) return;
    stage!.setPointerCapture(e.pointerId);
    down.set(e.pointerId, [...point(e)]);
    if (down.size === 1) moved = 0;
    if (down.size === 2) {
      pinch = gap();
      swipe = { x: 0, y: 0 };
    }
    drag = big && down.size === 1;
  }
  function pmove(e: PointerEvent) {
    const was = down.get(e.pointerId);
    if (!was) return;
    const [px, py] = point(e);
    const [dx, dy] = [px - was[0], py - was[1]];
    moved += Math.abs(dx) + Math.abs(dy);
    down.set(e.pointerId, [px, py]);
    if (down.size === 2) {
      const [a, b] = [...down.values()];
      const g = gap();
      zoomTo((z * g) / (pinch || g), (a[0] + b[0]) / 2, (a[1] + b[1]) / 2);
      pinch = g;
      moved = 99;
    } else if (big) {
      x = hold(x + dx, nw * z, w);
      y = hold(y + dy, nh * z, h);
    } else if (e.pointerType === 'touch') swipe = { x: swipe.x + dx, y: swipe.y + dy };
  }
  function pup(e: PointerEvent) {
    if (!down.delete(e.pointerId)) return;
    drag = false;
    const s = swipe;
    swipe = { x: 0, y: 0 };
    if (e.type === 'pointercancel' || down.size) return;
    if (Math.abs(s.x) > 60 && Math.abs(s.x) > Math.abs(s.y) * 1.5) return onStep(s.x < 0 ? 1 : -1);
    if (s.y > 90 && s.y > Math.abs(s.x) * 1.5) return onClose();
    if (e.pointerType === 'touch' && moved < 10) {
      if (e.timeStamp - lastTap < 300) toggle(e);
      lastTap = e.timeStamp;
    }
  }

  function key(e: KeyboardEvent): boolean {
    if (e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key === '+' || e.key === '=') zoomTo(z * 1.25);
    else if (e.key === '-') zoomTo(z / 1.25);
    else if (e.key === '0') zoomTo(fit);
    else if (e.key === '1') zoomTo(1);
    else return false;
    return true;
  }
  useView(() => ({ tools, key }));

  // The window changed: keep the picture inside.
  $effect(() => {
    x = hold(x, nw * z, w);
    y = hold(y, nh * z, h);
  });
  function loaded(e: Event) {
    const i = e.currentTarget as HTMLImageElement;
    // An SVG without a size of its own.
    nw = i.naturalWidth || 1024;
    nh = i.naturalHeight || 1024;
    // The neighbours are likely next: have them ready.
    if (!file.path || app.path !== file.path.split('/').slice(0, -1).join('/')) return;
    const pics = app.items.filter((q) => q.kind === 'file');
    const at = pics.findIndex((q) => q.name === file.name);
    for (const q of [pics[at + 1], pics[at - 1]])
      if (q && kind(q) === 'image' && !needsServerImage(q.name) && q.size < 15_000_000) new Image().src = fileUrl(join(app.path, q.name));
  }
  onMount(() => {
    // Svelte adds touch listeners as passive; the wheel must be ours alone.
    stage!.addEventListener('wheel', wheel, { passive: false });
  });
</script>

{#snippet tools()}
  <button class="btn" onclick={() => zoomTo(z / 1.25)} disabled={z <= Math.min(fit, 1) + 0.001} data-tip="Zoom out" data-kbd="−" aria-label="Zoom out"><Minus size={16} /></button>
  <button class="btn pct" onclick={() => toggle()} data-tip={zoom === null ? (fit < 0.95 ? 'Show in real size' : 'Zoom in') : 'Fit to window'} data-kbd={zoom === null ? '1' : '0'} aria-label="Zoom {Math.round(z * 100)} %">{Math.round(z * 100)} %</button>
  <button class="btn" onclick={() => zoomTo(z * 1.25)} disabled={z >= max - 0.001} data-tip="Zoom in" data-kbd="+" aria-label="Zoom in"><Plus size={16} /></button>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions (keys + − 0 1 do the same, handled by the frame) -->
<div bind:this={stage} bind:clientWidth={w} bind:clientHeight={h} class="pic" class:big class:drag
  onpointerdown={pdown} onpointermove={pmove} onpointerup={pup} onpointercancel={pup} ondblclick={(e) => toggle(e)}>
  {#if !nw && soft}<img class="soft" src={soft} alt="" />{/if}
  <img {src} alt={file.name} draggable="false" class:hide={!nw} onload={loaded} onerror={onFail} class:sharp={z > 3}
    style:width="{nw * z}px" style:height="{nh * z}px" style:transform="translate(-50%, -50%) translate({x + swipe.x}px, {y + Math.max(0, swipe.y)}px)" />
</div>

<style>
  .pic { position: absolute; inset: 0; overflow: hidden; touch-action: none; user-select: none; cursor: zoom-in; }
  .big { cursor: grab; }
  .drag { cursor: grabbing; }
  img { position: absolute; left: 50%; top: 50%; max-width: none; }
  .soft { inset: 0; width: 100%; height: 100%; object-fit: contain; }
  .hide { opacity: 0; }
  .sharp { image-rendering: pixelated; }
  .pct { min-width: 60px; font-size: 12.5px; font-variant-numeric: tabular-nums; }
</style>
