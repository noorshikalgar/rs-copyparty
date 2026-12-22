<script lang="ts">
  import { Folder, File, FileText, Image, Music, Video, Archive, FileCode, FileType } from '@lucide/svelte';
  import type { FileKind } from '../lib/format';

  let { kind, size = 16 }: { kind: FileKind; size?: number } = $props();
  const MAP = { dir: Folder, image: Image, audio: Music, video: Video, archive: Archive, code: FileCode, text: FileText, pdf: FileText, doc: FileText, font: FileType, file: File };
  const Icon = $derived(MAP[kind]);
</script>

<Icon {size} strokeWidth={size > 24 ? 1.25 : 1.75} class={kind === 'dir' ? 'ic-dir' : 'ic-file'} aria-hidden="true" />

<style>
  :global(svg.ic-dir) { fill: var(--folder-fill); color: var(--folder-line); }
  :global(svg.ic-file) { color: var(--text3); }
</style>
