<script lang="ts">
  // Smaller copies of the picked pictures. The originals always stay.
  import { ImageDown, Check } from '@lucide/svelte';
  import { picsDlg } from '../lib/layers.svelte';
  import { makePictures, type PicSize } from '../lib/actions';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();
  let box = $state<HTMLElement>();
  let size = $state<PicSize>('medium');
  let place = $state(false);

  const OPTIONS: { id: PicSize; label: string; px: string; use: string }[] = [
    { id: 'small', label: 'Small', px: '1280 px', use: 'For chat and email' },
    { id: 'medium', label: 'Medium', px: '2048 px', use: 'Sharp on any screen' },
    { id: 'large', label: 'Large', px: '4096 px', use: 'Good for prints' },
    { id: 'same', label: 'Same size, as JPG', px: '', use: 'Opens on every device' },
  ];
  const n = $derived(picsDlg.names.length);

  $effect(() => {
    if (!picsDlg.open) return;
    // HEIC, TIFF and the like: most people want a file that opens everywhere.
    size = picsDlg.convert ? 'same' : 'medium';
    place = false;
    queueMicrotask(() => box?.querySelector<HTMLElement>('[aria-checked=true][role=radio]')?.focus());
  });

  function close() {
    picsDlg.open = false;
    onClose();
  }
  function submit(e: SubmitEvent) {
    e.preventDefault();
    const names = [...picsDlg.names];
    close();
    void makePictures(names, size, place);
  }
  function radios(e: KeyboardEvent) {
    const dir = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!dir) return;
    e.preventDefault();
    const i = (OPTIONS.findIndex((o) => o.id === size) + dir + OPTIONS.length) % OPTIONS.length;
    size = OPTIONS[i].id;
    box?.querySelectorAll<HTMLElement>('[role=radio]')[i]?.focus();
  }
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); }
    if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('button:not([tabindex="-1"])')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      if (e.shiftKey && i <= 0) { e.preventDefault(); f.at(-1)?.focus(); }
      else if (!e.shiftKey && i === f.length - 1) { e.preventDefault(); f[0]?.focus(); }
    }
  }
</script>

{#if picsDlg.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div class="dlg card" bind:this={box} role="dialog" aria-modal="true" aria-labelledby="pc-h" tabindex="-1" onkeydown={key} in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
    <form onsubmit={submit}>
      <h2 id="pc-h"><ImageDown size={18} strokeWidth={1.75} /><span class="trunc">Make {n === 1 ? picsDlg.names[0] : `${n} pictures`} smaller</span></h2>
      <p class="note">{n === 1 ? 'A copy is put beside it. The original stays.' : 'Copies are put beside them. The originals stay.'}</p>
      <div class="opts" role="radiogroup" aria-label="Size" tabindex="-1" onkeydown={radios}>
        {#each OPTIONS as o (o.id)}
          <button type="button" role="radio" class="o" aria-checked={size === o.id} tabindex={size === o.id ? 0 : -1} onclick={() => (size = o.id)}>
            <span class="dot" aria-hidden="true">{#if size === o.id}<Check size={12} strokeWidth={3} />{/if}</span>
            <span class="t"><b>{o.label}</b><span>{o.use}</span></span>
            {#if o.px}<span class="px">{o.px}</span>{/if}
          </button>
        {/each}
      </div>
      <div class="sw">
        <span class="t"><b id="pc-place">Keep the location</b><span>Without it, the copy doesn’t say where it was taken</span></span>
        <button type="button" class="switch" role="switch" aria-checked={place} aria-labelledby="pc-place" onclick={() => (place = !place)}><i></i></button>
      </div>
      <div class="row">
        <button type="button" class="btn" onclick={close}>Cancel</button>
        <button type="submit" class="btn primary">{n === 1 ? 'Make a copy' : 'Make copies'}</button>
      </div>
    </form>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 14vh; translate: -50% 0; width: min(420px, calc(100vw - 32px)); max-height: 80vh; overflow: auto; z-index: 85; padding: 18px; outline: none; }
  form { display: grid; gap: 12px; grid-template-columns: minmax(0, 1fr); }
  h2 { margin: 0; font-size: 15px; font-weight: 600; display: flex; gap: 8px; align-items: center; min-width: 0; }
  h2 :global(svg) { color: var(--accent); flex: none; }
  .trunc { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .note { margin: -4px 0 0; color: var(--text2); font-size: 13px; }
  .opts { display: grid; gap: 6px; outline: none; }
  .o { display: flex; align-items: center; gap: 12px; padding: 8px 12px; border-radius: var(--r2); border: 1px solid var(--line2); text-align: left; cursor: pointer; transition: border-color 0.12s; }
  .o:hover { border-color: var(--text3); background: var(--hover); }
  .o[aria-checked='true'] { border-color: var(--accent); }
  .o:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .dot { flex: none; width: 18px; height: 18px; border-radius: 50%; border: 1px solid var(--line2); display: grid; place-items: center; }
  .o[aria-checked='true'] .dot { background: var(--accent); border-color: var(--accent); color: var(--on-accent); }
  .t { flex: 1; min-width: 0; display: grid; gap: 1px; }
  .t b { font-size: 13.5px; font-weight: 600; }
  .t span { font-size: 12.5px; color: var(--text2); }
  .px { font-size: 12.5px; color: var(--text2); font-variant-numeric: tabular-nums; }
  .sw { display: flex; align-items: center; gap: 12px; padding: 0 12px; }
  .switch { flex: none; width: 40px; height: 22px; border-radius: 11px; background: var(--line2); cursor: pointer; position: relative; transition: background 0.15s; }
  .switch i { position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%; background: var(--text); transition: translate 0.15s; box-shadow: 0 1px 2px rgba(0, 0, 0, 0.4); }
  .switch[aria-checked='true'] { background: var(--accent); }
  .switch[aria-checked='true'] i { translate: 18px 0; background: var(--on-accent); }
  .switch:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
  .row { display: flex; justify-content: flex-end; gap: 8px; }
</style>
