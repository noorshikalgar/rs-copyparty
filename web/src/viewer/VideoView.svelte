<script lang="ts">
  // Video.js 10 (Apache-2.0) in our colours. Subtitles lying next to the video ("film.srt", "film.en.vtt") come along.
  import '@videojs/html/video/player';
  import '@videojs/html/video/neutral-skin';
  import { onMount } from 'svelte';
  import { app } from '../lib/state.svelte';
  import { fileUrl, join } from '../lib/api';
  import { Volume2 } from '@lucide/svelte';
  import { loudness, sound, toggleLouder } from '../lib/sound.svelte';
  import { useView, decode, type ViewFile } from './bar.svelte';

  let { file, onFail }: { file: ViewFile; onFail: () => void } = $props();
  let video = $state<HTMLVideoElement>();
  let host = $state<HTMLElement>();
  let subs = $state.raw<{ label: string; lang: string; url: string }[] | null>(null);
  const VOL = 'rcp.volume';

  // The player's own keys work wherever the focus is in this window, not only inside it.
  function key(e: KeyboardEvent): boolean {
    if (!video || e.shiftKey || e.ctrlKey || e.metaKey || e.altKey) return false;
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
      case 'm': video.muted = !video.muted; return true;
    }
    return false;
  }
  useView(() => ({ tools, key, ownArrows: true, ownFull: true }));

  async function findSubs() {
    const base = file.name.replace(/\.[^.]+$/, '').toLowerCase();
    // `all`, not `items`: a list filtered to videos must not lose the subtitles.
    const near = file.path ? app.all.filter((x) => x.kind === 'file' && x.size < 5_000_000 && /\.(srt|vtt)$/i.test(x.name) && x.name.toLowerCase().startsWith(base + '.')) : [];
    const out: { label: string; lang: string; url: string }[] = [];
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
    // Two sounds at once help nobody: music in the player pauses.
    document.querySelector<HTMLAudioElement>('.player audio')?.pause();
    let gone = false;
    void findSubs().then((s) => (gone ? s.forEach((x) => URL.revokeObjectURL(x.url)) : (subs = s)));
    return () => {
      gone = true;
      subs?.forEach((x) => URL.revokeObjectURL(x.url));
      // Stop the download too, not only the picture.
      if (video) {
        video.pause();
        video.removeAttribute('src');
        video.load();
      }
    };
  });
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
  <button class="btn" onclick={toggleLouder} aria-pressed={sound.louder} data-tip={sound.louder ? 'Back to the sound as it is in the file' : 'For quiet films: lifts speech, keeps loud scenes as they are'} data-kbd="B"><Volume2 size={16} />Louder</button>
{/snippet}

{#if subs}
  <video-player bind:this={host}>
    <video-neutral-skin>
      <!-- svelte-ignore a11y_media_has_caption (added when a subtitle file lies next to the video) -->
      <video bind:this={video} use:loudness src={file.url} autoplay playsinline preload="metadata" onerror={onFail} onvolumechange={keepVolume}
        onloadedmetadata={() => { if (video && !video.videoWidth && /\.(mkv|avi|wmv|mpe?g|3gp|mov)$/i.test(file.name)) onFail(); }}>
        {#each subs as s (s.url)}<track kind="subtitles" src={s.url} srclang={s.lang} label={s.label} />{/each}
      </video>
    </video-neutral-skin>
  </video-player>
{/if}

<style>
  video-player, video-neutral-skin { display: block; width: 100%; height: 100%; }
  video-player {
    background: #000; color: #fff;
    --media-accent-color: var(--accent); --media-accent-text-color: var(--on-accent);
    --media-border-radius: 0px; --media-border-color: transparent; --media-object-fit: contain;
    --media-controls-before-start: visible; --media-focus-ring-color: transparent;
  }
  video { width: 100%; height: 100%; object-fit: contain; }
</style>
