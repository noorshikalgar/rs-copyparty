import { cubicOut } from 'svelte/easing';

// Motion rules (docs/design notes): enter 140 ms, leave 90 ms, nothing under reduced motion.
export const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;

export function pop(_node: Element, { out = false, y = 0, scale = 0.97 } = {}) {
  return {
    duration: reduced() ? 0 : out ? 90 : 140,
    easing: cubicOut,
    css: (t: number) => `opacity:${t};transform:translateY(${(1 - t) * y}px) scale(${scale + (1 - scale) * t})`,
  };
}

export function fade(_node: Element, { out = false } = {}) {
  return { duration: reduced() ? 0 : out ? 90 : 140, css: (t: number) => `opacity:${t}` };
}
