<script lang="ts">
  import type { ViewFile } from './bar.svelte';
  let { file, onFail }: { file: ViewFile; onFail: (e: unknown) => void } = $props();
  const family = `rcp-font-${Math.random().toString(36).slice(2)}`;
  let ready = $state(false);
  $effect(() => {
    let face: FontFace | null = null;
    fetch(file.url)
      .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`The server answered ${r.status}.`))))
      .then((b) => new FontFace(family, b).load())
      .then((f) => {
        face = f;
        document.fonts.add(f);
        ready = true;
      })
      .catch((e) => onFail(e instanceof DOMException ? new Error('The font file is damaged.') : e));
    return () => {
      if (face) document.fonts.delete(face);
    };
  });
  const LINE = 'The quick brown fox jumps over the lazy dog';
</script>

{#if ready}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex (so the keyboard can scroll it) -->
  <div class="font" style:font-family="'{family}'" tabindex="0" role="region" aria-label="Font sample">
    <p class="abc">ABCDEFGHIJKLMNOPQRSTUVWXYZ<br />abcdefghijklmnopqrstuvwxyz<br />0123456789 &amp; ! ? @ # % ( ) € £ ₹</p>
    {#each [64, 40, 28, 20, 16, 13] as s (s)}<div class="row"><span>{s} px</span><p style:font-size="{s}px">{LINE}</p></div>{/each}
  </div>
{/if}

<style>
  .font { height: 100%; overflow: auto; padding: 32px max(24px, calc(50% - 520px)); color: var(--text); }
  .abc { font-size: 32px; line-height: 1.4; margin: 0 0 32px; overflow-wrap: anywhere; }
  .row { padding: 16px 0; border-top: 1px solid var(--line); }
  .row span { font: 12.5px 'Inter Variable', system-ui, sans-serif; color: var(--text3); }
  .row p { margin: 4px 0 0; line-height: 1.25; overflow-wrap: anywhere; }
</style>
