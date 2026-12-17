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

export function download(url: string) {
  const a = document.createElement('a');
  a.href = url + (url.includes('?') ? '&' : '?') + 'dl';
  a.download = '';
  document.body.appendChild(a);
  a.click();
  a.remove();
}
