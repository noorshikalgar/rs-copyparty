// Hashes one file chunk by chunk with BLAKE3 (WASM), off the main thread.
// In: { file, chunk }. Out: { progress: bytes } … then { hashes } or { error }.
import { createBLAKE3 } from 'hash-wasm';

self.onmessage = async (e: MessageEvent<{ file: File; chunk: number }>) => {
  const { file, chunk } = e.data;
  try {
    const h = await createBLAKE3();
    const hashes: string[] = [];
    for (let off = 0; off < file.size; off += chunk) {
      const buf = new Uint8Array(await file.slice(off, off + chunk).arrayBuffer());
      h.init();
      h.update(buf);
      hashes.push(h.digest('hex'));
      self.postMessage({ progress: Math.min(file.size, off + chunk) });
    }
    self.postMessage({ hashes });
  } catch (err) {
    self.postMessage({ error: (err as Error).message || 'Couldn’t read the file.' });
  }
};
