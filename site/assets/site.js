// Copy buttons: <button class="copy" data-copy="#id or text">. Nothing else runs on the site.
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
