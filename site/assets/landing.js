// The landing page: parts come in as you reach them, the scrolling story, and the copy button. No libraries, no tracking.
const $ = (s) => document.querySelector(s), root = document.documentElement;
const calm = matchMedia('(prefers-reduced-motion: reduce)'), wide = matchMedia('(min-width: 1000px) and (min-height: 620px)');

// Each part comes in once, when it is reached.
const seen = new IntersectionObserver((list) => { for (const e of list) if (e.isIntersecting) { e.target.classList.add('in'); seen.unobserve(e.target); } }, { rootMargin: '0px 0px -8% 0px' });
document.querySelectorAll('.rise').forEach((e) => seen.observe(e));

// The story: six beats over the scene's height. The last three are the same step seen by three people.
const scene = $('.scene'), steps = [...document.querySelectorAll('.step')], who = $('.who'), tabs = [...who.querySelectorAll('button')], BEATS = 6;
let at = -1;
const see = (n) => { who.dataset.who = n; tabs.forEach((t, i) => t.setAttribute('aria-pressed', i === n)); };
const live = () => root.classList.contains('live');
function show() {
  if (!live()) return;
  const box = scene.getBoundingClientRect(), run = box.height - innerHeight;
  const b = Math.max(0, Math.min(BEATS - 1, Math.floor((-box.top / run) * BEATS)));
  if (b === at) return;
  at = b;
  steps.forEach((s, i) => s.classList.toggle('on', i === Math.min(b, 3)));
  see(Math.max(0, b - 3));
}
function fit() { root.classList.toggle('live', wide.matches && !calm.matches); at = -1; show(); }
tabs.forEach((t, i) => (t.onclick = () => {
  if (!live()) return see(i);
  const run = scene.offsetHeight - innerHeight;
  scrollTo({ top: scene.getBoundingClientRect().top + scrollY + (run * (i + 3.5)) / BEATS, behavior: 'smooth' });
}));
addEventListener('scroll', show, { passive: true });
// Unpack the pictures before they are needed, so the first change doesn't stutter.
const near = new IntersectionObserver((l) => { if (l.some((e) => e.isIntersecting)) { near.disconnect(); scene.querySelectorAll('img').forEach((i) => { i.loading = 'eager'; i.decode().catch(() => {}); }); } }, { rootMargin: '100%' });
near.observe(scene);
wide.addEventListener('change', fit);
calm.addEventListener('change', fit);
fit();

$('[data-copy]').onclick = async (e) => {
  const b = e.currentTarget;
  try { await navigator.clipboard.writeText(b.dataset.copy); } catch { return; }
  b.classList.add('done'); b.setAttribute('aria-label', 'Copied');
  setTimeout(() => { b.classList.remove('done'); b.setAttribute('aria-label', 'Copy the command'); }, 1600);
};
