// navigator.clipboard only exists on HTTPS or localhost. Most LAN use is plain http,
// so fall back to the old textarea + execCommand path.
export async function copyText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && window.isSecureContext) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    /* fall through */
  }
  const ta = document.createElement('textarea');
  ta.value = text;
  ta.setAttribute('readonly', '');
  ta.style.cssText = 'position:fixed;opacity:0;pointer-events:none';
  document.body.appendChild(ta);
  ta.select();
  let ok = false;
  try {
    ok = document.execCommand('copy');
  } catch {
    ok = false;
  }
  ta.remove();
  return ok;
}

/** Save a file; `name` is for blob: URLs, the server names its own. */
export function download(url: string, name = '') {
  const a = document.createElement('a');
  a.href = url.startsWith('blob:') ? url : url + (url.includes('?') ? '&' : '?') + 'dl';
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
}
