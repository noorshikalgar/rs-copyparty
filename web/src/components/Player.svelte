<script lang="ts">
  // The small player, for music and for a video that was made small. It lives outside the file list, so it keeps
  // playing while you browse. One player for both, with one playing list: two sounds at once help nobody.
  // Media keys, headphone buttons and the lock screen control it too (Media Session).
  import { Play, Pause, SkipForward, SkipBack, X, Music, Film, ListMusic, ListVideo, Volume2, Maximize2, ArrowRightToLine, ArrowLeftToLine } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { player, toast, type Track } from '../lib/layers.svelte';
  import { play, toggleAuto, toggleSide, following, stopPlayer, openTrack, dropFromList, NextUp } from '../lib/playing.svelte';
  import { fileUrl } from '../lib/api';
  import { loudness, sound, toggleLouder } from '../lib/sound.svelte';
  import { pop } from '../lib/motion';

  let audio = $state<HTMLMediaElement>();
  let playing = $state(false);
  const t = $derived(player.t);
  let dur = $state(0);

  const idx = $derived(player.track ? player.queue.findIndex((q) => q.path === player.track!.path) : -1);
  const title = $derived(player.track?.name.replace(/\.[^.]+$/, '') ?? '');
  const folder = $derived(player.track?.path.split('/').slice(-2, -1)[0] ?? '');
  const many = $derived(player.queue.length > 1);
  const video = $derived(!!player.track?.video);
  const up = new NextUp();
  const mmss = (s: number) => (isFinite(s) ? `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}` : '–:––');

  function next() {
    if (!many) return stop();
    up.cancel();
    player.track = player.queue[(idx + 1) % player.queue.length];
  }
  /** Like every player: past the first 3 seconds, Previous restarts the track. */
  function prev() {
    if (!audio) return;
    up.cancel();
    if (audio.currentTime > 3 || !many) return void (audio.currentTime = 0);
    player.track = player.queue[(idx - 1 + player.queue.length) % player.queue.length];
  }
  function toggle() {
    if (playing) audio?.pause();
    else void audio?.play();
  }
  function stop() {
    audio?.pause();
    up.cancel();
    stopPlayer();
  }
  function ended() {
    if (!play.auto) return;
    if (!video && !many) return stop();
    const n = following(player.queue, player.track!.path);
    if (!n) return;
    // Song to song at once, as music should; a video leaves a moment to say no.
    if (video) up.start(n, (t) => (player.track = t));
    else player.track = n;
  }
  function pick(t: Track) {
    up.cancel();
    if (t.path === player.track?.path) toggle();
    else player.track = t;
  }
  function expand() {
    if (player.track) void openTrack(player.track);
  }
  // From the viewer it comes with the second it was at.
  let startAt = 0;
  $effect.pre(() => {
    if (player.track) untrack(() => (startAt = player.t));
  });
  function ready() {
    if (!audio) return;
    if (audio instanceof HTMLVideoElement && !audio.videoWidth) return failed();
    if (startAt && startAt < audio.duration - 1) audio.currentTime = startAt;
    startAt = 0;
  }

  // What else sits at the bottom moves up by this much: the uploads on the same side, and on phones everything.
  function dock(node: HTMLElement) {
    const root = document.documentElement.style;
    const o = new ResizeObserver(() => root.setProperty('--dock', `${node.offsetHeight + 8}px`));
    o.observe(node);
    $effect(() => root.setProperty('--dock-r', play.right ? 'var(--dock)' : '0px'));
    return { destroy: () => { o.disconnect(); root.removeProperty('--dock'); root.removeProperty('--dock-r'); } };
  }
  let open = $state(false);
  let ul = $state<HTMLElement>();
  $effect(() => {
    void player.track;
    ul?.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' });
  });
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
    toast(`Can’t play “${player.track?.name}”. Your browser doesn’t support this format.`, { icon: video ? Film : Music, kind: 'warn' });
    // On to the next one, but not round and round when none of them plays.
    const n = player.queue[idx + 1];
    if (n) player.track = n;
    else stop();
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
  <div class="player card" class:right={play.right} class:video class:open use:dock role="region" aria-label={video ? 'Video player' : 'Audio player'} in:pop={{ y: 12, scale: 1 }} out:pop={{ out: true, y: 12, scale: 1 }}>
    {#if video}
      <!-- svelte-ignore a11y_media_has_caption (subtitles are in the big view) -->
      <video bind:this={audio} use:loudness src={fileUrl(player.track.path)} autoplay playsinline bind:currentTime={player.t} bind:duration={dur}
        onclick={() => (matchMedia('(max-width: 760px)').matches ? expand() : toggle())} ondblclick={expand} onloadedmetadata={ready}
        onplay={() => { playing = true; up.cancel(); }} onpause={() => (playing = false)} onended={ended} onerror={failed}></video>
    {:else}
      <audio bind:this={audio} use:loudness src={fileUrl(player.track.path)} autoplay bind:currentTime={player.t} bind:duration={dur}
        onplay={() => (playing = true)} onpause={() => (playing = false)} onended={ended} onerror={failed}></audio>
      <div class="art"><Music size={16} /></div>
    {/if}
    {#if up.track}
      <div class="t next" role="status"><span class="n">Next in {up.left} s</span><span class="nm">{up.track.name.replace(/\.[^.]+$/, '')}</span></div>
      <div class="top"><button class="btn sm" onclick={() => up.cancel()}>Cancel</button></div>
    {:else}
      <div class="t" data-tip={player.track.name}><span class="nm">{title}</span>{#if many}<span class="n">{idx + 1} of {player.queue.length}</span>{/if}</div>
      <div class="top">
        <button class="btn sm wide" onclick={toggleSide} data-tip={play.right ? 'Move to the left' : 'Move to the right'} aria-label={play.right ? 'Move to the left' : 'Move to the right'}>{#if play.right}<ArrowLeftToLine size={16} />{:else}<ArrowRightToLine size={16} />{/if}</button>
        {#if video}<button class="btn sm wide" onclick={expand} data-tip="Back to the big view" aria-label="Make big"><Maximize2 size={16} /></button>{/if}
        <button class="btn sm phone" onclick={toggle} aria-label={playing ? 'Pause' : 'Play'}>{#if playing}<Pause size={18} />{:else}<Play size={18} />{/if}</button>
        <button class="btn sm phone" onclick={() => (open = !open)} aria-label="Playing list" aria-expanded={open}>{#if video}<ListVideo size={18} />{:else}<ListMusic size={18} />{/if}</button>
        <button class="btn sm" onclick={stop} data-tip="Stop and close" aria-label="Stop and close"><X size={16} /></button>
      </div>
    {/if}
    <div class="ln">
      <span>{mmss(t)}</span>
      <div class="pb" role="slider" tabindex="0" aria-label="Position" aria-valuemin={0} aria-valuemax={Math.round(dur) || 0}
        aria-valuenow={Math.round(t)} aria-valuetext="{mmss(t)} of {mmss(dur)}" onclick={seek} onkeydown={seekKey}
        data-tip="Click to jump · ← → 5 s">
        <i style:width="{dur ? (t / dur) * 100 : 0}%"></i>
      </div>
      <span>{mmss(dur)}</span>
    </div>
    <div class="ctl">
      <button class="btn sm wide" onclick={() => (open = !open)} data-tip={open ? 'Hide the playing list' : 'Playing list'} aria-label="Playing list" aria-expanded={open}>{#if video}<ListVideo size={16} />{:else}<ListMusic size={16} />{/if}</button>
      <div class="mid">
        {#if many}<button class="btn sm" onclick={prev} data-tip="Previous (again: restart)" aria-label="Previous track"><SkipBack size={16} /></button>{/if}
        <button class="btn sm main wide" onclick={toggle} data-tip={playing ? 'Pause' : 'Play'} aria-label={playing ? 'Pause' : 'Play'}>
          {#if playing}<Pause size={18} />{:else}<Play size={18} />{/if}
        </button>
        {#if many}<button class="btn sm" onclick={next} data-tip="Next track" aria-label="Next track"><SkipForward size={16} /></button>{/if}
      </div>
      <button class="btn sm" class:on={sound.louder} onclick={toggleLouder} aria-pressed={sound.louder} aria-label="Louder" data-tip={sound.louder ? 'Louder is on' : 'Louder: for quiet files'}><Volume2 size={16} /></button>
    </div>
    {#if open}
      <div class="list">
        <div class="auto"><span id="pl-auto">Play next automatically</span>
          <button class="switch" role="switch" aria-checked={play.auto} aria-labelledby="pl-auto" onclick={toggleAuto}><i></i></button></div>
        <ul bind:this={ul} aria-label="Playing list">
          {#each player.queue as q (q.path)}
            {@const now = q.path === player.track.path}
            <li class:now>
              <button class="pick" onclick={() => pick(q)} aria-current={now || undefined} data-tip={q.name}>
                {#if now}<Play size={14} />{:else if q.video}<Film size={14} />{:else}<Music size={14} />{/if}<span class="nm">{q.name.replace(/\.[^.]+$/, '')}</span></button>
              <button class="btn sm rm" onclick={() => dropFromList(q)} data-tip="Take off the list" aria-label="Take {q.name} off the list"><X size={14} /></button>
            </li>
          {/each}
        </ul>
        <p>To add more: use the menu (⋯) of a song or video in any folder.</p>
      </div>
    {/if}
  </div>
{/if}

<style>
  /* On the right the names of the files stay free. On the left it sits just beside the sidebar; share pages have none. */
  .player { position: fixed; left: 256px; bottom: 52px; width: 360px; z-index: 50; padding: 8px 8px 8px 12px; display: grid; grid-template-columns: auto minmax(0, 1fr) auto; column-gap: 12px; align-items: center; overflow: hidden; }
  :global(.app.mini) ~ .player { left: 72px; }
  :global(.app.shared) ~ .player { left: 16px; }
  .player.right { left: auto; right: 16px; }
  video { grid-column: 1 / -1; width: calc(100% + 20px); margin: -8px -8px 8px -12px; aspect-ratio: 16 / 9; background: #000; cursor: pointer; object-fit: contain; }
  .art { width: 36px; height: 36px; border-radius: var(--r2); display: grid; place-items: center; background: var(--accent-soft); color: var(--accent); }
  .t { min-width: 0; display: grid; }
  .video .t { grid-column: 1 / 3; }
  .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .t .nm { font-weight: 600; }
  .n { color: var(--text3); font-size: 12.5px; font-variant-numeric: tabular-nums; }
  .top, .mid { display: flex; align-items: center; }
  .ln, .ctl, .list { grid-column: 1 / -1; }
  .ln { display: flex; align-items: center; gap: 8px; margin: 6px 4px 0 0; font-size: 12.5px; color: var(--text3); font-variant-numeric: tabular-nums; }
  .ctl { display: grid; grid-template-columns: 1fr auto 1fr; margin-left: -4px; }
  .ctl > :first-child { justify-self: start; }
  .ctl > :last-child { justify-self: end; }
  .mid { gap: 4px; grid-column: 2; }
  .on { color: var(--accent); background: var(--accent-soft); }
  .pb { flex: 1; height: 14px; display: flex; align-items: center; position: relative; cursor: pointer; border-radius: 2px; }
  .pb::before { content: ''; position: absolute; left: 0; right: 0; height: 3px; border-radius: 2px; background: var(--line2); }
  .pb:hover::before, .pb:focus-visible::before { height: 5px; }
  .pb i { position: relative; height: 3px; border-radius: 2px; background: var(--accent); }
  .pb:hover i, .pb:focus-visible i { height: 5px; }
  .pb:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  /* The list opens above, so the buttons stay under the pointer. */
  .list { order: -1; margin: -8px -8px 8px -12px; border-bottom: 1px solid var(--line); padding: 8px; }
  .auto { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 4px 8px 10px; font-size: 13px; }
  ul { list-style: none; margin: 0; padding: 0; max-height: min(240px, 30vh); overflow: auto; }
  li { display: flex; align-items: center; border-radius: var(--r2); color: var(--text2); }
  li:hover { background: var(--hover); }
  li.now { background: var(--accent-soft); color: var(--text); }
  .pick { flex: 1; min-width: 0; min-height: 32px; display: flex; align-items: center; gap: 8px; padding: 0 8px; font-size: 13px; text-align: left; cursor: pointer; color: inherit; border-radius: var(--r2); }
  .pick:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  .pick :global(svg) { flex: none; color: var(--text3); }
  .now .pick :global(svg) { color: var(--accent); }
  .list p { margin: 8px 8px 0; font-size: 12.5px; color: var(--text3); }
  .phone { display: none; }
  /* Phones: one slim bar. The rest opens with the list. */
  @media (max-width: 760px) {
    .player, .player.right, :global(.app.mini) ~ .player, :global(.app.shared) ~ .player { left: 8px; right: 8px; width: auto; padding: 8px; row-gap: 0; }
    .wide { display: none; }
    .phone { display: inline-flex; }
    .btn { min-width: 44px; height: 44px; }
    video { grid-column: 1; width: 80px; margin: 0; border-radius: var(--r2); }
    .video .t { grid-column: 2; }
    .t .nm { font-size: 13px; }
    .pick { min-height: 44px; }
    .ctl { display: none; }
    .open .ctl { display: grid; margin: 0; }
    .mid { gap: 24px; }
    .list { margin: -8px -8px 8px; }
    .pb { height: 24px; }
  }
  @media (prefers-reduced-motion: no-preference) { .pb::before, .pb i { transition: height 0.12s; } }
</style>
