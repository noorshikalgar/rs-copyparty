// The first and last 64 KB of many files, as one BLAKE3 hash each: enough to ask the server "do you have this?".
// Same rule as `edges` in src/dupes.rs. In: File[]. Out: { done: count } … then { edges: (string | null)[] }.
import { createBLAKE3 } from 'hash-wasm';

const EDGE = 64 * 1024;
self.onmessage = async (e: MessageEvent<File[]>) => {
  const h = await createBLAKE3();
  const out: (string | null)[] = [];
  for (const f of e.data) {
    try {
      h.init();
      h.update(new Uint8Array(await f.slice(0, EDGE).arrayBuffer()));
      if (f.size > EDGE) h.update(new Uint8Array(await f.slice(Math.max(EDGE, f.size - EDGE)).arrayBuffer()));
      out.push(h.digest('hex'));
    } catch {
      out.push(null); // can't be read now: the upload will say why
    }
    if (out.length % 20 === 0) self.postMessage({ done: out.length });
  }
  self.postMessage({ edges: out });
};
