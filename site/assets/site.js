// Copy buttons, a scroll reveal, the screen carousel and doc heading anchors. No tracking, no libraries.
document.documentElement.classList.add('js');
document.addEventListener('click', async (e) => {
  const b = e.target.closest('.copy');
  if (!b) return;
  const src = b.dataset.copy;
  const el = src.startsWith('#') ? document.querySelector(src) : null;
  const text = el ? el.innerText : src;
  try {
    await navigator.clipboard.writeText(text.trim());
    const was = b.textContent;
    b.textContent = 'Copied';
    setTimeout(() => (b.textContent = was), 1400);
  } catch {
    b.textContent = 'Select and copy';
  }
});

// Reveal on scroll: [data-reveal] fades up once; [data-stagger] does its children one after another.
const io = new IntersectionObserver((es) => {
  for (const e of es) if (e.isIntersecting) { e.target.classList.add('in'); io.unobserve(e.target); }
}, { rootMargin: '0px 0px -10% 0px' });
document.querySelectorAll('[data-reveal], [data-stagger]').forEach((el) => {
  if (el.matches('[data-stagger]')) [...el.children].forEach((c, i) => c.style.setProperty('--i', i));
  io.observe(el);
});

// Carousel: scroll-snap track; arrows, dots and keys move it; the caption follows the screen in view.
document.querySelectorAll('.car').forEach((car) => {
  const track = car.querySelector('.track');
  const slides = [...track.children];
  const dots = [...car.querySelectorAll('.dots button')];
  const caps = [...car.querySelectorAll('.cap')];
  let cur = 0;
  const show = (i) => {
    cur = i;
    dots.forEach((d, k) => d.setAttribute('aria-selected', String(k === i)));
    caps.forEach((c, k) => (c.hidden = k !== i));
  };
  const go = (i) => {
    i = (i + slides.length) % slides.length;
    if (i === cur) return;
    auto = true;
    track.scrollTo({ left: slides[i].offsetLeft - track.offsetLeft });
    show(i);
  };
  // Swipes and trackpads move the track by hand: follow them once the scroll settles. Scrolls started by the
  // arrows or dots are skipped, or the caption would flick back to the old screen mid-way (a double blink).
  let auto = false, t = 0;
  track.addEventListener('scroll', () => {
    clearTimeout(t);
    t = setTimeout(() => {
      const i = Math.round(track.scrollLeft / (slides[0].offsetWidth + 24));
      if (!auto && i !== cur && i >= 0 && i < slides.length) show(i);
      auto = false;
    }, 120);
  }, { passive: true });
  car.querySelectorAll('.arrow').forEach((b) => b.addEventListener('click', () => go(cur + Number(b.dataset.dir))));
  dots.forEach((d, i) => d.addEventListener('click', () => go(i)));
  track.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowRight') { e.preventDefault(); go(cur + 1); }
    if (e.key === 'ArrowLeft') { e.preventDefault(); go(cur - 1); }
  });
});

// Docs: "On this page" follows the scroll.
const toc = [...document.querySelectorAll('.toc a')];
if (toc.length) {
  const heads = toc.map((a) => document.querySelector(a.getAttribute('href'))).filter(Boolean);
  const mark = () => {
    let on = 0;
    heads.forEach((h, i) => { if (h.getBoundingClientRect().top < 120) on = i; });
    toc.forEach((a, i) => a.classList.toggle('on', i === on));
  };
  addEventListener('scroll', mark, { passive: true });
  mark();
}

// Docs sidebar: fold the current list before leaving, unfold the new one after arriving.
const side = document.querySelector('.side');
if (side) {
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const list = side.querySelector('.toc');
  if (list && sessionStorage.getItem('rcp-unfold')) list.classList.add('unfold');
  sessionStorage.removeItem('rcp-unfold');
  side.querySelectorAll(':scope > a').forEach((a) => a.addEventListener('click', (e) => {
    if (a.getAttribute('aria-current') === 'page' || e.ctrlKey || e.metaKey || e.shiftKey || still) return;
    sessionStorage.setItem('rcp-unfold', '1');
    if (!list) return;
    e.preventDefault();
    list.animate([{ maxHeight: list.scrollHeight + 'px', opacity: 1 }, { maxHeight: '0px', opacity: 0 }],
      { duration: 220, easing: 'cubic-bezier(0.4, 0, 1, 1)', fill: 'forwards' }).finished.then(() => (location.href = a.href));
  }));
}

// Phones: a menu button for the header links.
const bar = document.querySelector('.top');
if (bar) {
  const nav = bar.querySelector('nav');
  nav.id ||= 'site-nav';
  const b = document.createElement('button');
  b.className = 'menu-btn';
  b.setAttribute('aria-label', 'Menu');
  b.setAttribute('aria-expanded', 'false');
  b.setAttribute('aria-controls', nav.id);
  const icon = (open) => open
    ? '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M18 6 6 18M6 6l12 12"/></svg>'
    : '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h16M4 12h16M4 17h16"/></svg>';
  b.innerHTML = icon(false);
  const set = (open) => { bar.classList.toggle("open", open); b.setAttribute('aria-expanded', String(open)); b.innerHTML = icon(open); };
  b.addEventListener('click', () => set(!bar.classList.contains('open')));
  nav.addEventListener('click', (e) => { if (e.target.closest('a')) set(false); });
  addEventListener('keydown', (e) => { if (e.key === 'Escape') set(false); });
  nav.before(b);
}
// Docs chips: keep the current page in view.
document.querySelector('.side a[aria-current="page"]')?.scrollIntoView({ block: 'nearest', inline: 'center' });

// Docs tables with three or more text columns become cards on phones (site.css, .stack). Tick tables stay tables.
for (const t of document.querySelectorAll('article table')) {
  const heads = [...t.querySelectorAll('th')].map((h) => h.textContent);
  const cells = [...t.querySelectorAll('td')];
  if (heads.length < 3 || cells.some((c) => c.textContent === '✓')) continue;
  t.classList.add('stack');
  for (const c of cells) c.dataset.th = heads[c.cellIndex];
}
