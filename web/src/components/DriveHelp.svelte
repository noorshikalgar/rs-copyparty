<script lang="ts">
  // "Connect as a drive": the WebDAV address and the few steps per system.
  import { HardDrive, Copy, Check, TriangleAlert } from '@lucide/svelte';
  import { driveHelp } from '../lib/layers.svelte';
  import { app } from '../lib/state.svelte';
  import { copyText } from '../lib/clipboard';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  const url = `${location.origin}/dav/`;
  const https = location.protocol === 'https:';
  const os = /Mac/i.test(navigator.userAgent) ? 'mac' : /Win/i.test(navigator.userAgent) ? 'win' : 'linux';
  let tab = $state<'win' | 'mac' | 'linux'>(os);
  let copied = $state(false);
  let box = $state<HTMLDivElement>();

  $effect(() => {
    if (driveHelp.open) queueMicrotask(() => box?.querySelector<HTMLElement>('[data-first]')?.focus());
  });
  function close() {
    driveHelp.open = false;
    onClose();
  }
  async function copy() {
    if (await copyText(url)) {
      copied = true;
      setTimeout(() => (copied = false), 1600);
    }
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
  }
</script>

{#if driveHelp.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="dh-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <h2 id="dh-h"><HardDrive size={18} strokeWidth={1.75} />Connect as a drive</h2>
    <p class="note">Open your files in Explorer, Finder or your file manager, like a disk. You see the same folders and can do the same things as here{app.info?.accounts ? ', after signing in with the same name and password' : ''}.</p>
    <div class="link">
      <input readonly value={url} aria-label="Drive address" onfocus={(e) => e.currentTarget.select()} />
      <button class="btn" data-first onclick={copy}>{#if copied}<Check size={16} />Copied{:else}<Copy size={16} />Copy{/if}</button>
    </div>
    <div class="tabs" role="tablist" aria-label="Your system">
      <button role="tab" aria-selected={tab === 'win'} onclick={() => (tab = 'win')}>Windows</button>
      <button role="tab" aria-selected={tab === 'mac'} onclick={() => (tab = 'mac')}>macOS</button>
      <button role="tab" aria-selected={tab === 'linux'} onclick={() => (tab = 'linux')}>Linux</button>
    </div>
    <div role="tabpanel" class="steps">
      {#if tab === 'win'}
        <ol>
          <li>Open <b>This PC</b>, then <b>Map network drive</b>.</li>
          <li>Paste the address into <b>Folder</b> and press <b>Finish</b>.</li>
          <li>Sign in when asked.</li>
        </ol>
        {#if !https && app.info?.accounts}
          <p class="warn"><TriangleAlert size={14} /><span>Windows only sends passwords over <b>https</b>. Put the server behind your HTTPS proxy, or ask whoever runs it to allow plain http on your PC.</span></p>
        {/if}
      {:else if tab === 'mac'}
        <ol>
          <li>In <b>Finder</b>, choose <b>Go › Connect to Server</b> (<kbd>⌘ K</kbd>).</li>
          <li>Paste the address and press <b>Connect</b>.</li>
          <li>Sign in when asked.</li>
        </ol>
      {:else}
        <ol>
          <li>In your file manager, open <b>Other Locations</b> or <b>Connect to Server</b>.</li>
          <li>Type the address with <b>{https ? 'davs' : 'dav'}://</b> in front instead of {https ? 'https' : 'http'}://.</li>
          <li>Sign in when asked. Or mount it with <b>davfs2</b>.</li>
        </ol>
      {/if}
    </div>
    <p class="note small">Deleting from the drive moves things to the trash, like here. Replacing a file needs permission to delete.</p>
    <div class="row"><button class="btn primary" onclick={close}>Done</button></div>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 14vh; translate: -50% 0; width: min(480px, calc(100vw - 32px)); z-index: 85; padding: 18px; outline: none; display: grid; gap: 12px; }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; }
  h2 :global(svg) { color: var(--accent); }
  .note { margin: 0; color: var(--text2); font-size: 13px; line-height: 1.5; }
  .small { font-size: 12.5px; color: var(--text3); }
  .link { display: flex; gap: 6px; }
  input { flex: 1; min-width: 0; height: 36px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--surface); color: var(--text); padding: 0 10px; font-size: 13px; }
  input:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  .tabs { display: flex; gap: 2px; border-bottom: 1px solid var(--line2); }
  .tabs button { height: 32px; padding: 0 12px; font-size: 13px; color: var(--text2); border-bottom: 2px solid transparent; margin-bottom: -1px; }
  .tabs button:hover { color: var(--text); }
  .tabs button[aria-selected='true'] { color: var(--text); border-bottom-color: var(--accent); font-weight: 600; }
  .tabs button:focus-visible { outline: 2px solid var(--accent); outline-offset: -2px; }
  ol { margin: 0; padding-left: 20px; display: grid; gap: 6px; font-size: 13.5px; color: var(--text); line-height: 1.45; }
  .warn { margin: 10px 0 0; display: flex; gap: 6px; align-items: flex-start; font-size: 12.5px; color: var(--warn); line-height: 1.45; }
  .warn :global(svg) { flex: none; margin-top: 2px; }
  .row { display: flex; justify-content: flex-end; }
  kbd { font-size: 12.5px; }
</style>
