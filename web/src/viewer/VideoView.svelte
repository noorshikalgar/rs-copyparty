<script lang="ts">
  // Video.js 10 (Apache-2.0) in our colours. Subtitles lying next to the video ("film.srt", "film.en.vtt") come along.
  import '@videojs/html/video/player';
  import '@videojs/html/video/neutral-skin';
  import { onMount, untrack } from 'svelte';
  import { app } from '../lib/state.svelte';
  import { fileUrl, join } from '../lib/api';
  import { Volume2, ListVideo, PictureInPicture2, X } from '@lucide/svelte';
  import { loudness, sound, toggleLouder } from '../lib/sound.svelte';
  import { player, type Track } from '../lib/layers.svelte';
  import { play, toggleAuto, showList, viewer, videoList, setVideoList, following, minimise, openTrack, NextUp } from '../lib/playing.svelte';
  import PlayList from '../components/PlayList.svelte';
  import { useView, decode, type ViewFile } from './bar.svelte';

  let { file, onFail, onClose }: { file: ViewFile; onFail: () => void; onClose: () => void } = $props();
  let video = $state<HTMLVideoElement>();
  let host = $state<HTMLElement>();
  type Sub = { label: string; lang: string; url: string };
  /** What is playing, with its subtitles. Both change together, and the player itself stays. */
  let cur = $state.raw<{ file: ViewFile; subs: Sub[] } | null>(null);
  let startAt = 0;
  let still = $state(false);
  let begun = false; // about to start, it says it is paused: that only counts once it has played
  let gone = false;
  let handedOver = false; // a plain flag: while a component goes away, Svelte shows it state as it was before
  const up = new NextUp();
  const list = $derived(file.path ? videoList(file.path) : []);
  const pos = $derived(list.findIndex((q) => q.path === file.path));
  const many = $derived(list.length > 1);
  // A phone on its side has no room for both: there the list waits until it is asked for.
  const low = matchMedia('(max-height: 480px)').matches;
  let lowList = $state(false);
  const listed = $derived(many && (low ? lowList : play.list));
  const flipList = () => (low ? (lowList = !lowList) : showList(!play.list));
  const VOL = 'rcp.volume';

  // The player's own keys work wherever the focus is in this window, not only inside it.
  function key(e: KeyboardEvent): boolean {
    if (e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return false;
    if (e.key.toLowerCase() === 'i' && file.path) { small(); return true; }
    if (e.key.toLowerCase() === 'l' && many) { flipList(); return true; }
    if (!video) return false;
    const onButton = (e.target as Element).closest('button, a');
    switch (e.key.length === 1 ? e.key.toLowerCase() : e.key) {
      case ' ': if (onButton) return false; // falls through
      case 'k': if (video.paused) void video.play().catch(() => {}); else video.pause(); return true;
      case 'ArrowRight': video.currentTime = Math.min(video.duration || 0, video.currentTime + 10); return true;
      case 'ArrowLeft': video.currentTime = Math.max(0, video.currentTime - 10); return true;
      case 'ArrowUp': video.muted = false; video.volume = Math.min(1, video.volume + 0.1); return true;
      case 'ArrowDown': video.volume = Math.max(0, video.volume - 0.1); return true;
      case 'f': if (document.fullscreenElement) void document.exitFullscreen(); else void host?.requestFullscreen().catch(() => {}); return true;
      case 'b': toggleLouder(); return true;
      case 'n': if (!up.track) return false; up.now(); return true;
      case 'Escape': if (!up.track) return false; up.cancel(); return true;
      case 'm': video.muted = !video.muted; return true;
    }
    return false;
  }
  useView(() => ({
    tools, key, ownArrows: true, ownFull: true,
    nav: many ? { pos, total: list.length, step: (d) => to(list[(pos + d + list.length) % list.length]), list: flipList } : undefined,
  }));
  function to(t: Track) {
    if (t.path === file.path) return void (video?.paused ? video.play().catch(() => {}) : video?.pause());
    if (t.video) return void openTrack(t);
    // A song in the list: that is for the small player.
    handedOver = true;
    player.queue = list;
    viewer.list = null;
    player.track = t;
    onClose();
  }

  async function findSubs(file: ViewFile) {
    const base = file.name.replace(/\.[^.]+$/, '').toLowerCase();
    // `all`, not `items`: a list filtered to videos must not lose the subtitles.
    const near = file.path ? app.all.filter((x) => x.kind === 'file' && x.size < 5_000_000 && /\.(srt|vtt)$/i.test(x.name) && x.name.toLowerCase().startsWith(base + '.')) : [];
    const out: Sub[] = [];
    for (const s of near) {
      try {
        const r = await fetch(fileUrl(join(app.path, s.name)));
        if (!r.ok) continue;
        let t = decode(new Uint8Array(await r.arrayBuffer()), true) ?? '';
        // SRT is VTT with commas in its times.
        if (/\.srt$/i.test(s.name)) t = 'WEBVTT\n\n' + t.replace(/^\ufeff/, '').replace(/\r/g, '').replace(/(\d\d:\d\d:\d\d),(\d{3})/g, '$1.$2');
        const lang = s.name.slice(base.length + 1).split('.').slice(0, -1).join('.');
        let label = lang || 'Subtitles';
        try {
          if (/^[a-z]{2,3}(-\w+)?$/i.test(lang)) label = new Intl.DisplayNames(undefined, { type: 'language' }).of(lang) ?? lang;
        } catch {
          /* not a language code */
        }
        out.push({ label, lang: /^[a-z]{2,3}(-\w+)?$/i.test(lang) ? lang : 'und', url: URL.createObjectURL(new Blob([t], { type: 'text/vtt' })) });
      } catch {
        /* the video plays without them */
      }
    }
    return out;
  }

  onMount(() => {
    return () => {
      gone = true;
      up.cancel();
      cur?.subs.forEach((x) => URL.revokeObjectURL(x.url));
      // Closed, not made small: that list is over.
      if (!handedOver) {
        viewer.list = null;
        if (!player.track) player.queue = [];
      }
      // Stop the download too, not only the picture.
      if (video) {
        video.pause();
        video.removeAttribute('src');
        video.load();
      }
    };
  });
  const url = $derived(file.url); // a refresh of the folder gives a new `file` with the same address
  $effect(() => {
    void url;
    untrack(() => void load(file));
  });
  async function load(f: ViewFile) {
    up.cancel();
    still = player.still;
    begun = false;
    player.still = false;
    if (f.path && player.track?.path === f.path) {
      // It was in the small player: go on from there.
      startAt = player.t;
      player.track = null;
    } else if (player.track) document.querySelector<HTMLMediaElement>('.player :is(audio, video)')?.pause(); // two sounds help nobody
    const subs = await findSubs(f);
    if (gone || f.url !== url) return subs.forEach((x) => URL.revokeObjectURL(x.url));
    const old = cur;
    cur = { file: f, subs };
    old?.subs.forEach((x) => URL.revokeObjectURL(x.url));
  }
  function ready() {
    if (!video) return;
    if (!video.videoWidth && /\.(mkv|avi|wmv|mpe?g|3gp|mov)$/i.test(file.name)) return onFail();
    rename();
    if (startAt && startAt < video.duration - 1) video.currentTime = startAt;
    startAt = 0;
  }
  /** The player's own button at the seek line opens a window of the browser's. Ours is meant: same list, same page.
   *  Its button, its menu and its key all end up in these two calls. A video inside a zip has no small player. */
  function ownSmall(v: HTMLVideoElement) {
    if (!file.path) return void (v.disablePictureInPicture = true);
    v.requestPictureInPicture = () => { small(); return new Promise(() => {}); };
    const w = v as HTMLVideoElement & { webkitSetPresentationMode?: (m: string) => void };
    const real = w.webkitSetPresentationMode?.bind(v);
    if (real) w.webkitSetPresentationMode = (m) => (m === 'picture-in-picture' ? small() : real(m));
  }
  function rename() {
    const skin = host?.querySelector('video-neutral-skin')?.shadowRoot;
    for (const b of skin?.querySelectorAll<HTMLElement & { label: string }>('media-pip-button') ?? []) {
      if (b.getAttribute('role') === 'button') b.label = 'Make small';
      else b.style.display = 'none'; // the right-click menu would still call it picture-in-picture
    }
  }
  function small() {
    if (handedOver) return;
    if (document.fullscreenElement) void document.exitFullscreen();
    handedOver = true;
    minimise(file.path, file.name, !video ? startAt : video.ended ? 0 : video.currentTime, begun && video ? video.paused : still);
    onClose();
  }
  function ended() {
    const n = play.auto ? following(list, file.path) : null;
    if (n) up.start(n, to);
  }
  $effect(() => {
    if (!video) return;
    try {
      const v = JSON.parse(localStorage.getItem(VOL) ?? 'null');
      if (typeof v?.volume === 'number') video.volume = Math.max(0, Math.min(1, v.volume));
      if (v?.muted) video.muted = true;
    } catch {
      /* first time, or storage is off */
    }
  });
  const keepVolume = () => {
    try {
      localStorage.setItem(VOL, JSON.stringify({ volume: video!.volume, muted: video!.muted }));
    } catch {
      /* storage is off */
    }
  };
</script>

{#snippet tools()}
  <button class="btn" onclick={toggleLouder} aria-pressed={sound.louder} aria-label="Louder" data-tip={sound.louder ? 'Back to the sound as it is in the file' : 'For quiet films: lifts speech, keeps loud scenes as they are'} data-kbd="B"><Volume2 size={16} /><span class="txt">Louder</span></button>
  {#if many}<button class="btn" onclick={flipList} aria-pressed={listed} aria-label="Playing list" data-tip={listed ? 'Hide the list' : 'Show the list'} data-kbd="L"><ListVideo size={16} /><span class="txt">List</span></button>{/if}
  {#if file.path}<button class="btn" onclick={small} aria-label="Make small" data-tip="Keep watching in the corner while you browse" data-kbd="I"><PictureInPicture2 size={16} /></button>{/if}
{/snippet}

<!-- Going full screen drops the focus, and with it every key: the player takes it.
     In full screen the browser keeps Escape for itself: leaving also says no to the next video. -->
<svelte:document onfullscreenchange={() => {
  if (!document.fullscreenElement) up.cancel();
  else if (host && !host.contains(document.activeElement)) host.focus();
}} />

{#if cur}
<div class="watch" class:listed>
  <video-player bind:this={host} tabindex="-1">
    <video-neutral-skin>
      <!-- svelte-ignore a11y_media_has_caption (added when a subtitle file lies next to the video) -->
      <video bind:this={video} use:loudness use:ownSmall src={cur.file.url} autoplay={!still} playsinline preload="metadata" onerror={onFail} onvolumechange={keepVolume}
        onloadedmetadata={ready} onended={ended} onplay={() => { begun = true; up.cancel(); }} onseeking={() => up.cancel()}>
        {#each cur.subs as s (s.url)}<track kind="subtitles" src={s.url} srclang={s.lang} label={s.label} />{/each}
      </video>
    </video-neutral-skin>
    {#if up.track}
      <!-- Inside the player, or full screen would hide it. -->
      <div class="next" role="status">
        <span class="when">Next in {up.left} s</span>
        <b>{up.track.name.replace(/\.[^.]+$/, '')}</b>
        <div class="two">
          <button class="btn primary" onclick={() => up.now()} data-kbd="N">Play now</button>
          <button class="btn" onclick={() => up.cancel()} data-kbd="Esc"><X size={16} />Cancel</button>
        </div>
      </div>
    {/if}
  </video-player>
  {#if listed}
    <aside aria-label="Playing list">
      <header><h3>Playing list</h3><span>{pos + 1} of {list.length}</span><button class="btn sm" onclick={flipList} data-tip="Hide the list" data-kbd="L" aria-label="Hide the list"><X size={16} /></button></header>
      <div class="auto"><span id="vl-auto">Play next automatically</span>
        <button class="switch" role="switch" aria-checked={play.auto} aria-labelledby="vl-auto" onclick={toggleAuto}><i></i></button></div>
      <PlayList big {list} current={file.path} onPick={to} onOrder={(l) => setVideoList(file.path, l)} onRemove={(t) => setVideoList(file.path, list.filter((q) => q.path !== t.path))} />
    </aside>
  {/if}
</div>
{/if}

<style>
  .watch { height: 100%; display: grid; grid-template: minmax(0, 1fr) / minmax(0, 1fr); }
  .watch.listed { grid-template-columns: minmax(0, 1fr) clamp(280px, 28vw, 380px); }
  aside { min-width: 0; min-height: 0; display: flex; flex-direction: column; padding: 8px; border-left: 1px solid var(--line); background: var(--bg); }
  aside header { display: flex; align-items: center; gap: 8px; padding: 0 0 0 8px; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; }
  aside header span { flex: 1; font-size: 12.5px; color: var(--text3); font-variant-numeric: tabular-nums; }
  .auto { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 8px 12px; font-size: 13px; color: var(--text2); }
  /* A phone held upright: the video on top, the list under it. */
  @media (max-width: 760px) and (orientation: portrait) {
    .watch.listed { grid-template: minmax(220px, 40%) minmax(0, 1fr) / minmax(0, 1fr); }
    aside { border-left: 0; border-top: 1px solid var(--line); }
  }
  video-player, video-neutral-skin { display: block; width: 100%; height: 100%; }
  video-player {
    background: #000; color: #fff;
    --media-accent-color: var(--accent); --media-accent-text-color: var(--on-accent);
    --media-border-radius: 0px; --media-border-color: transparent; --media-object-fit: contain;
    --media-controls-before-start: visible; --media-focus-ring-color: transparent;
  }
  video-player { position: relative; outline: none; }
  .next { position: absolute; right: 16px; bottom: 88px; width: min(320px, calc(100% - 32px)); z-index: 5; display: grid; gap: 4px; padding: 14px 16px; border-radius: var(--r3); background: var(--panel, var(--bg)); color: var(--text); border: 1px solid var(--line2); box-shadow: 0 12px 32px rgba(0, 0, 0, 0.5); }
  .next b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { font-size: 12.5px; color: var(--text2); font-variant-numeric: tabular-nums; }
  .two { display: flex; gap: 8px; margin-top: 8px; }
  video { width: 100%; height: 100%; object-fit: contain; }
</style>
