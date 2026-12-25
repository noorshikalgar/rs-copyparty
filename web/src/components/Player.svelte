<script lang="ts">
  // Mini audio player. It lives outside the file list, so music keeps playing while you browse.
  // Media keys, headphone buttons and the lock screen control it too (Media Session).
  import { Play, Pause, SkipForward, SkipBack, X, Music } from '@lucide/svelte';
  import { player, toast } from '../lib/layers.svelte';
  import { fileUrl } from '../lib/api';
  import { loudness } from '../lib/sound.svelte';
  import { pop } from '../lib/motion';

  let audio = $state<HTMLAudioElement>();
  let playing = $state(false);
  let t = $state(0);
  let dur = $state(0);

  const idx = $derived(player.track ? player.queue.findIndex((q) => q.path === player.track!.path) : -1);
  const title = $derived(player.track?.name.replace(/\.[^.]+$/, '') ?? '');
  const folder = $derived(player.track?.path.split('/').slice(-2, -1)[0] ?? '');
  const many = $derived(player.queue.length > 1);
  const mmss = (s: number) => (isFinite(s) ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : '–:––');

  function next() {
    if (!many) return stop();
    player.track = player.queue[(idx + 1) % player.queue.length];
  }
  /** Like every player: past the first 3 seconds, Previous restarts the track. */
  function prev() {
    if (!audio) return;
    if (audio.currentTime > 3 || !many) return void (audio.currentTime = 0);
    player.track = player.queue[(idx - 1 + player.queue.length) % player.queue.length];
  }
  function toggle() {
    if (playing) audio?.pause();
    else void audio?.play();
  }
  function stop() {
    audio?.pause();
    player.track = null;
  }
  function jump(to: number) {
    if (audio && dur) audio.currentTime = Math.max(0, Math.min(dur, to));
  }
  function seek(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    jump(((e.clientX - r.left) / r.width) * dur);
  }
  function seekKey(e: KeyboardEvent) {
    const step = { ArrowLeft: -5, ArrowRight: 5, ArrowDown: -5, ArrowUp: 5, PageDown: -30, PageUp: 30 }[e.key];
    if (step != null) jump(t + step);
    else if (e.key === 'Home') jump(0);
    else if (e.key === 'End') jump(dur - 1);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
  function failed() {
    toast(`Can’t play “${player.track?.name}”. Your browser doesn’t support this format.`, { icon: Music, kind: 'warn' });
    next();
  }

  // The OS media controls: what's playing, and what the buttons do.
  $effect(() => {
    const ms = navigator.mediaSession;
    if (!ms) return;
    if (!player.track) {
      ms.metadata = null;
      return;
    }
    ms.metadata = new MediaMetadata({ title, album: folder, artist: 'rs-copyparty' });
    const set = (a: MediaSessionAction, h: MediaSessionActionHandler | null) => {
      try {
        ms.setActionHandler(a, h);
      } catch {
        /* this browser lacks that action */
      }
    };
    set('play', () => void audio?.play());
    set('pause', () => audio?.pause());
    set('stop', stop);
    set('previoustrack', prev);
    set('nexttrack', many ? next : null);
    set('seekto', (d) => d.seekTime != null && jump(d.seekTime));
    return () => {
      for (const a of ['play', 'pause', 'stop', 'previoustrack', 'nexttrack', 'seekto'] as MediaSessionAction[]) set(a, null);
    };
  });
  $effect(() => {
    if (navigator.mediaSession) navigator.mediaSession.playbackState = player.track ? (playing ? 'playing' : 'paused') : 'none';
  });
</script>

{#if player.track}
  <div class="player card" role="region" aria-label="Audio player" in:pop={{ y: 12, scale: 1 }} out:pop={{ out: true, y: 12, scale: 1 }}>
    <audio bind:this={audio} use:loudness src={fileUrl(player.track.path)} autoplay bind:currentTime={t} bind:duration={dur}
      onplay={() => (playing = true)} onpause={() => (playing = false)} onended={next} onerror={failed}></audio>
    <div class="art"><Music size={16} /></div>
    <div class="t trunc" data-tip={player.track.name}>{title}{#if many}<span class="n">{idx + 1} of {player.queue.length}</span>{/if}</div>
    <div class="ctl">
      {#if many}<button class="btn sm" onclick={prev} data-tip="Previous (again: restart)" aria-label="Previous track"><SkipBack size={16} /></button>{/if}
      <button class="btn sm" onclick={toggle} data-tip={playing ? 'Pause' : 'Play'} aria-label={playing ? 'Pause' : 'Play'}>
        {#if playing}<Pause size={16} />{:else}<Play size={16} />{/if}
      </button>
      {#if many}<button class="btn sm" onclick={next} data-tip="Next track" aria-label="Next track"><SkipForward size={16} /></button>{/if}
      <button class="btn sm" onclick={stop} data-tip="Stop and close" aria-label="Stop and close"><X size={16} /></button>
    </div>
    <div class="ln">
      <span>{mmss(t)}</span>
      <div class="pb" role="slider" tabindex="0" aria-label="Position" aria-valuemin={0} aria-valuemax={Math.round(dur) || 0}
        aria-valuenow={Math.round(t)} aria-valuetext="{mmss(t)} of {mmss(dur)}" onclick={seek} onkeydown={seekKey}
        data-tip="Click to jump · ← → 5 s">
        <i style:width="{dur ? (t / dur) * 100 : 0}%"></i>
      </div>
      <span>{mmss(dur)}</span>
    </div>
  </div>
{/if}

<style>
  /* Sits just right of the sidebar, whatever its width; share pages have none. */
  .player { position: fixed; left: 256px; bottom: 52px; width: 360px; z-index: 50; padding: 10px 12px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 4px 12px; align-items: center; }
  :global(.app.mini) ~ .player { left: 72px; }
  :global(.app.shared) ~ .player { left: 16px; }
  .art { width: 36px; height: 36px; border-radius: var(--r2); display: grid; place-items: center; background: var(--accent-soft); color: var(--accent); grid-row: span 2; }
  .t { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .n { font-weight: 400; color: var(--text3); font-size: 12.5px; }
  .n::before { content: "·"; margin: 0 6px; }
  .ctl { display: flex; grid-row: span 2; }
  .ln { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--text3); font-variant-numeric: tabular-nums; }
  .pb { flex: 1; height: 14px; display: flex; align-items: center; position: relative; cursor: pointer; border-radius: 2px; }
  .pb::before { content: ''; position: absolute; left: 0; right: 0; height: 3px; border-radius: 2px; background: var(--line2); }
  .pb:hover::before, .pb:focus-visible::before { height: 5px; }
  .pb i { position: relative; height: 3px; border-radius: 2px; background: var(--accent); }
  .pb:hover i, .pb:focus-visible i { height: 5px; }
  .pb:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  @media (max-width: 760px) { .player, :global(.app.mini) ~ .player, :global(.app.shared) ~ .player { left: 12px; right: 12px; width: auto; } }
  @media (prefers-reduced-motion: no-preference) { .pb::before, .pb i { transition: height 0.12s; } }
</style>
