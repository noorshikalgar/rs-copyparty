<script lang="ts">
  // Mini audio player. It lives outside the file list, so music keeps playing while you browse.
  import { Play, Pause, SkipForward, X, Music } from '@lucide/svelte';
  import { player, toast } from '../lib/layers.svelte';
  import { fileUrl } from '../lib/api';
  import { pop } from '../lib/motion';

  let audio = $state<HTMLAudioElement>();
  let playing = $state(false);
  let t = $state(0);
  let dur = $state(0);

  const idx = $derived(player.track ? player.queue.findIndex((q) => q.path === player.track!.path) : -1);
  const title = $derived(player.track?.name.replace(/\.[^.]+$/, '') ?? '');
  const mmss = (s: number) => (isFinite(s) ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : '–:––');

  function next() {
    if (player.queue.length < 2) return stop();
    player.track = player.queue[(idx + 1) % player.queue.length];
  }
  function stop() {
    audio?.pause();
    player.track = null;
  }
  function seek(e: MouseEvent) {
    if (!audio || !dur) return;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    audio.currentTime = ((e.clientX - r.left) / r.width) * dur;
  }
  function failed() {
    toast(`Can’t play “${player.track?.name}”. Your browser doesn’t support this format.`, { icon: Music, kind: 'warn' });
    next();
  }
</script>

{#if player.track}
  <div class="player card" role="region" aria-label="Audio player" in:pop={{ y: 12, scale: 1 }} out:pop={{ out: true, y: 12, scale: 1 }}>
    <audio bind:this={audio} src={fileUrl(player.track.path)} autoplay bind:currentTime={t} bind:duration={dur}
      onplay={() => (playing = true)} onpause={() => (playing = false)} onended={next} onerror={failed}></audio>
    <div class="art"><Music size={16} /></div>
    <div class="t trunc">{title}</div>
    <div class="ctl">
      <button class="btn sm" onclick={() => (playing ? audio?.pause() : audio?.play())} data-tip={playing ? 'Pause' : 'Play'} aria-label={playing ? 'Pause' : 'Play'}>
        {#if playing}<Pause size={16} />{:else}<Play size={16} />{/if}
      </button>
      {#if player.queue.length > 1}<button class="btn sm" onclick={next} data-tip="Next track" aria-label="Next track"><SkipForward size={16} /></button>{/if}
      <button class="btn sm" onclick={stop} data-tip="Stop and close" aria-label="Stop and close"><X size={16} /></button>
    </div>
    <div class="ln">
      <span>{mmss(t)}</span>
      <button class="pb" onclick={seek} aria-label="Seek" data-tip="Click to jump"><i style:width="{dur ? (t / dur) * 100 : 0}%"></i></button>
      <span>{mmss(dur)}</span>
    </div>
  </div>
{/if}

<style>
  .player { position: fixed; left: 256px; bottom: 52px; width: 340px; z-index: 50; padding: 10px 12px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; gap: 4px 12px; align-items: center; }
  .art { width: 36px; height: 36px; border-radius: var(--r2); display: grid; place-items: center; background: var(--accent-soft); color: var(--accent); grid-row: span 2; }
  .t { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ctl { display: flex; grid-row: span 2; }
  .ln { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--text3); }
  .pb { flex: 1; height: 12px; display: flex; align-items: center; position: relative; }
  .pb::before { content: ''; position: absolute; left: 0; right: 0; height: 3px; border-radius: 2px; background: var(--line2); }
  .pb i { position: relative; height: 3px; border-radius: 2px; background: var(--text2); }
  @media (max-width: 760px) { .player { left: 12px; right: 12px; width: auto; } }
</style>
