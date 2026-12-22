<script lang="ts">
  import { X, Download, Link, Eye, FolderOpen, Files } from '@lucide/svelte';
  import { app, go } from '../lib/state.svelte';
  import { thumbUrl, hasThumb, join } from '../lib/api';
  import { kind, sizeText, exact, ago } from '../lib/format';
  import { downloadTargets, copyLinks, openPreview, toggleDetails } from '../lib/actions';
  import FileIcon from './FileIcon.svelte';

  // What the panel describes: the selection if several, else the item under the cursor.
  const many = $derived(app.sel.size > 1 ? app.items.filter((x) => app.sel.has(x.name)) : null);
  const it = $derived(many ? null : app.items[app.cur] ?? null);
  const k = $derived(it ? kind(it) : 'file');
  const path = $derived(it ? join(app.path, it.name) : '');
  const ext = $derived(it?.kind === 'file' && it.name.includes('.') ? it.name.split('.').pop()!.toUpperCase() : '');
  let broken = $state('');
  const KIND = { dir: 'Folder', image: 'Image', audio: 'Audio', video: 'Video', archive: 'Archive', code: 'Code', text: 'Text', pdf: 'PDF', doc: 'Word document', font: 'Font', file: 'File' };
</script>

<aside class="details" aria-label="Details">
  <header>
    <span>Details</span>
    <button class="btn sm" onclick={toggleDetails} data-tip="Hide details" data-kbd="I" aria-label="Hide details"><X size={16} /></button>
  </header>

  {#if many}
    <div class="hero"><Files size={40} strokeWidth={1.25} /></div>
    <h3>{many.length} items selected</h3>
    <dl>
      <dt>Files</dt><dd>{many.filter((x) => x.kind === 'file').length}</dd>
      <dt>Folders</dt><dd>{many.filter((x) => x.kind === 'dir').length}</dd>
      <dt>Size</dt><dd>{sizeText(many.reduce((a, b) => a + b.size, 0))} <span class="dim">(files only)</span></dd>
    </dl>
    <div class="acts">
      <button class="btn primary" onclick={downloadTargets}><Download size={16} />Download zip</button>
      <button class="btn" onclick={copyLinks} data-tip="Copy {many.length} links" aria-label="Copy {many.length} links"><Link size={16} /></button>
    </div>
  {:else if it}
    {#key path}
      <div class="hero" class:img={hasThumb(k, it.name, app.info)}>
        {#if hasThumb(k, it.name, app.info) && broken !== path}
          <img src={thumbUrl(path, 640, it.modified)} alt="Preview of {it.name}" decoding="async" onerror={() => (broken = path)} />
        {:else}<FileIcon kind={k} size={44} />{/if}
      </div>
    {/key}
    <h3>{it.name}</h3>
    <dl>
      <dt>Kind</dt><dd>{KIND[k]}{ext ? ` · ${ext}` : ''}</dd>
      {#if it.kind === 'file'}<dt>Size</dt><dd>{sizeText(it.size)} <span class="dim">({it.size.toLocaleString()} bytes)</span></dd>{/if}
      {#if it.modified}<dt>Modified</dt><dd>{exact(it.modified)} <span class="dim">({ago(it.modified)})</span></dd>{/if}
      <dt>Where</dt><dd class="path">/{app.path}</dd>
    </dl>
    <div class="acts">
      {#if it.kind === 'dir'}
        <button class="btn primary" onclick={() => go(path)}><FolderOpen size={16} />Open</button>
        <button class="btn" onclick={downloadTargets} data-tip="Download as zip" data-kbd="D" aria-label="Download as zip"><Download size={16} /></button>
      {:else}
        <button class="btn primary" onclick={downloadTargets}><Download size={16} />Download</button>
        <button class="btn" onclick={() => openPreview(app.cur)} data-tip="Preview" data-kbd="Space" aria-label="Preview"><Eye size={16} /></button>
      {/if}
      <button class="btn" onclick={copyLinks} data-tip="Copy link" data-kbd="Ctrl C" aria-label="Copy link"><Link size={16} /></button>
    </div>
  {:else}
    <p class="none">Select a file to see its details.</p>
  {/if}
</aside>

<style>
  .details { width: 300px; flex: none; border-left: 1px solid var(--line); display: flex; flex-direction: column; overflow: auto; padding: 0 16px 16px; }
  header { display: flex; align-items: center; justify-content: space-between; height: 44px; font-size: 12.5px; font-weight: 600; color: var(--text3); text-transform: uppercase; letter-spacing: 0.04em; margin-right: -8px; }
  .hero { height: 160px; border-radius: var(--r3); background: var(--raise); display: grid; place-items: center; color: var(--text3); overflow: hidden; }
  .hero img { width: 100%; height: 100%; object-fit: contain; }
  h3 { margin: 14px 0 10px; font-size: 14px; font-weight: 600; overflow-wrap: anywhere; line-height: 1.35; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 6px 12px; margin: 0; font-size: 12.5px; }
  dt { color: var(--text3); }
  dd { margin: 0; color: var(--text); overflow-wrap: anywhere; }
  .dim { color: var(--text3); }
  .path { font-variant-ligatures: none; }
  .acts { display: flex; gap: 6px; margin-top: 16px; }
  .acts .primary { flex: 1; justify-content: center; }
  .none { color: var(--text3); font-size: 13px; margin-top: 24px; text-align: center; }
  @media (max-width: 1000px) { .details { display: none; } }
</style>
