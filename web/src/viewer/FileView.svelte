<script lang="ts">
  // Picks the right view for a file. Each one is loaded only when it is needed, so the app itself stays small.
  import { Download, FileQuestion, ImageOff, VideoOff, FileX, RefreshCw } from '@lucide/svelte';
  import { untrack } from 'svelte';
  import { sizeText, isZip } from '../lib/format';
  import { download } from '../lib/clipboard';
  import { downloadTargets } from '../lib/actions';
  import { head, looksText, type ViewFile } from './bar.svelte';
  import ImageView from './ImageView.svelte';

  let { file, onStep, onClose, inZip = false }: { file: ViewFile; onStep: (d: number) => void; onClose: () => void; inZip?: boolean } = $props();
  const ctl = new AbortController();
  $effect(() => () => ctl.abort());

  type Trouble = { icon: typeof FileX; title: string; text: string; retry?: boolean };
  let trouble = $state.raw<Trouble | null>(null);
  let tries = $state(0);
  // The next video may be fine.
  const at = $derived(file.url);
  $effect(() => { void at; untrack(() => (trouble = null)); });
  const ext = $derived(file.name.includes('.') ? file.name.split('.').pop()!.toLowerCase() : '');

  /** An unknown ending says nothing: look at the first bytes. */
  async function probe(): Promise<'text' | 'none'> {
    if (!file.size) return 'text';
    return looksText((await head(file.url, 4096, ctl.signal)).bytes) ? 'text' : 'none';
  }
  const shape = $derived.by(() => {
    if (file.kind === 'code' || file.kind === 'text') return 'text';
    if (file.kind === 'archive') return isZip(file.name) && !inZip ? 'zip' : 'none';
    return file.kind === 'dir' ? 'none' : file.kind;
  });
  const save = () => (file.path ? downloadTargets() : download(file.url, file.name));
  const bad = (e: unknown): Trouble => ({ icon: FileX, title: 'This file can’t be opened', text: (e as Error)?.message || 'It may have been moved, or the server can’t be reached.', retry: true });
  const cantLoad = (e: unknown) => (trouble = bad(e));
  const none: Trouble = $derived({
    icon: FileQuestion,
    title: 'No preview for this kind of file',
    text: file.kind === 'archive' ? `Only zip files can be looked into. Download this one to open it (${sizeText(file.size)}).` : `Download it to open it on your device (${sizeText(file.size)}).`,
  });
</script>

{#snippet say(t: Trouble)}
  {@const Icon = t.icon}
  <div class="msg">
    <Icon size={40} strokeWidth={1.25} />
    <h3>{t.title}</h3>
    <p>{t.text}</p>
    <div class="two">
      <button class="btn primary" onclick={save}><Download size={16} />Download</button>
      {#if t.retry}<button class="btn" onclick={() => { trouble = null; tries++; }}><RefreshCw size={16} />Try again</button>{/if}
    </div>
  </div>
{/snippet}
{#snippet wait()}<div class="msg"><span class="spin" role="status" aria-label="Loading"></span></div>{/snippet}

{#key tries}
  {#if trouble}
    {@render say(trouble)}
  {:else if shape === 'image'}
    <ImageView {file} {onStep} {onClose} onFail={() => (trouble = { icon: ImageOff, title: 'This image can’t be shown', text: 'Your browser doesn’t know this format, or the file is damaged.' })} />
  {:else if shape === 'video'}
    {#await import('./VideoView.svelte')}{@render wait()}{:then v}
      <v.default {file} {onClose} onFail={() => (trouble = { icon: VideoOff, title: 'This video can’t play in the browser', text: `Browsers play MP4 and WebM best${ext && !/^(mp4|webm|m4v)$/.test(ext) ? `, and this one is .${ext}` : ', but this one uses a format yours doesn’t know'}. Download it to watch it in a video player.` })} />
    {:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'audio'}
    <!-- svelte-ignore a11y_media_has_caption -->
    <div class="msg"><audio src={file.url} controls autoplay></audio></div>
  {:else if shape === 'pdf'}
    {#await import('./PdfView.svelte')}{@render wait()}{:then v}<v.default {file} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'text'}
    {#await import('./TextView.svelte')}{@render wait()}{:then v}<v.default {file} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'doc'}
    {#await import('./DocxView.svelte')}{@render wait()}{:then v}<v.default {file} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'font'}
    {#await import('./FontView.svelte')}{@render wait()}{:then v}<v.default {file} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'zip'}
    {#await import('./ZipView.svelte')}{@render wait()}{:then v}<v.default {file} {onClose} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
  {:else if shape === 'file'}
    {#await untrack(probe)}{@render wait()}{:then p}
      {#if p === 'text'}
        {#await import('./TextView.svelte')}{@render wait()}{:then v}<v.default {file} onFail={cantLoad} />{:catch e}{@render say(bad(e))}{/await}
      {:else}{@render say(none)}{/if}
    {:catch e}{#if e.name !== 'AbortError'}{@render say(bad(e))}{/if}{/await}
  {:else}
    {@render say(none)}
  {/if}
{/key}

<style>
  .msg { height: 100%; display: grid; place-content: center; justify-items: center; text-align: center; gap: 4px; color: var(--text2); padding: 24px; }
  .msg > :global(svg) { color: var(--text3); }
  .msg h3 { margin: 8px 0 0; font-size: 15px; color: var(--text); }
  .msg p { margin: 0 0 12px; max-width: 420px; line-height: 1.5; }
  .two { display: flex; gap: 8px; flex-wrap: wrap; justify-content: center; }
  .msg audio { width: min(520px, 86vw); }
  /* Only shown when the wait is real. */
  .spin { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--line2); border-top-color: var(--accent); animation: spin 0.8s linear infinite, show 0.1s 0.2s backwards; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes show { from { opacity: 0; } }
</style>
