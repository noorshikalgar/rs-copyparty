// The docs: "on this page", the folding sidebar list, chips on phones, tables as cards. No libraries, no tracking.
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
