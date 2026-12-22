import hljs from 'highlight.js/lib/common';
import dockerfile from 'highlight.js/lib/languages/dockerfile';
import dos from 'highlight.js/lib/languages/dos';
import nginx from 'highlight.js/lib/languages/nginx';
import powershell from 'highlight.js/lib/languages/powershell';
import MarkdownIt from 'markdown-it';

hljs.registerLanguage('dockerfile', dockerfile);
hljs.registerLanguage('dos', dos);
hljs.registerLanguage('nginx', nginx);
hljs.registerLanguage('powershell', powershell);
hljs.registerAliases(['svelte', 'vue'], { languageName: 'xml' });
hljs.registerAliases(['conf', 'cfg', 'env', 'properties'], { languageName: 'ini' });

/** Colouring more than this makes the page stutter; the text is shown plain instead. */
const MAX_COLOUR = 400_000;
const PER_BLOCK = 200;
const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

function langOf(name: string): string | undefined {
  const base = name.toLowerCase();
  if (/^(dockerfile|makefile)/.test(base)) return base.startsWith('d') ? 'dockerfile' : 'makefile';
  const ext = base.split('.').pop()!;
  if (/^(txt|log|nfo|srt|vtt|csv|tsv)$/.test(ext) || !base.includes('.')) return undefined;
  return hljs.getLanguage(ext) ? ext : undefined;
}

export interface Block { from: number; count: number; html: string }
/** Lines with numbers, in blocks the browser can skip while they are off screen (long logs stay fast). */
export function codeLines(body: string, name: string, cut: boolean): Block[] {
  const text = body.replace(/^\ufeff/, '').replace(/\r\n?/g, '\n');
  const lang = text.length <= MAX_COLOUR ? langOf(name) : undefined;
  const lines = (lang ? hljs.highlight(text, { language: lang, ignoreIllegals: true }).value : esc(text)).split('\n');
  // The last line may stand half in the part that wasn't read; a final line break is no line of its own.
  if (lines.length > 1 && (cut || lines.at(-1) === '')) lines.pop();
  const out: Block[] = [];
  // A colour can go on over several lines (comments): close it at the end of each and open it again on the next.
  let open: string[] = [];
  let buf = '';
  let from = 0;
  lines.forEach((l, i) => {
    const pre = open.join('');
    for (const m of l.matchAll(/<span[^>]*>|<\/span>/g)) {
      if (m[0] === '</span>') open.pop();
      else open.push(m[0]);
    }
    buf += `<span class="ln" data-n="${i + 1}">${pre}${l}${'</span>'.repeat(open.length)}</span>`;
    if ((i + 1) % PER_BLOCK === 0 || i === lines.length - 1) {
      out.push({ from, count: i + 1 - from, html: buf });
      from = i + 1;
      buf = '';
    }
  });
  return out;
}

/** Markdown as HTML. HTML inside the file stays text, and pictures from other servers are links: opening a file must
 *  not run anything or tell anyone about it. */
export function markdown(src: string, path: string, fileUrl: (p: string) => string): string {
  const md = new MarkdownIt({ html: false, linkify: true });
  const dir = path.split('/').slice(0, -1);
  /** "../img/a.png" next to the file → its address here. Null = leave as it is. */
  const local = (href: string): string | null => {
    if (!path || /^([a-z][a-z0-9+.-]*:|\/\/|#)/i.test(href)) return null;
    let rel: string;
    try {
      rel = decodeURIComponent(href.split(/[?#]/)[0]);
    } catch {
      return null;
    }
    const out = rel.startsWith('/') ? [] : [...dir];
    for (const p of rel.split('/')) {
      if (p === '..') out.pop();
      else if (p && p !== '.') out.push(p);
    }
    return fileUrl(out.join('/')) + (rel.endsWith('/') ? '/' : '');
  };
  md.renderer.rules.link_open = (t, i, o, _e, self) => {
    const href = String(t[i].attrGet('href') ?? '');
    t[i].attrSet('href', local(href) ?? href);
    if (!href.startsWith('#')) {
      t[i].attrSet('target', '_blank');
      t[i].attrSet('rel', 'noopener noreferrer');
    }
    return self.renderToken(t, i, o);
  };
  md.renderer.rules.image = (t, i) => {
    const s = String(t[i].attrGet('src') ?? '');
    const here = local(s);
    const alt = md.utils.escapeHtml(t[i].content || s);
    if (here) return `<img src="${md.utils.escapeHtml(here)}" alt="${alt}" loading="lazy">`;
    return /^https?:/i.test(s) ? `<a href="${md.utils.escapeHtml(s)}" target="_blank" rel="noopener noreferrer">Picture: ${alt}</a>` : alt;
  };
  return md.render(src);
}

export interface Table { head: string[]; rows: string[][]; num: boolean[]; more: boolean }
export function parseCsv(src: string, tabs: boolean, max: number): Table {
  const s = src.replace(/^\ufeff/, '');
  const first = s.slice(0, (s.indexOf('\n') + 1 || s.length + 1) - 1);
  const count = (c: string) => first.split(c).length;
  const sep = tabs ? '\t' : [',', ';', '\t', '|'].reduce((a, b) => (count(b) > count(a) ? b : a));
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = '';
  let quoted = false;
  let i = 0;
  const endRow = () => {
    row.push(cell);
    if (row.length > 1 || row[0] !== '') rows.push(row);
    row = [];
    cell = '';
  };
  for (; i < s.length && rows.length <= max; i++) {
    const c = s[i];
    if (quoted) {
      if (c !== '"') cell += c;
      else if (s[i + 1] === '"') cell += s[++i];
      else quoted = false;
    } else if (c === '"' && cell === '') quoted = true;
    else if (c === sep) {
      row.push(cell);
      cell = '';
    } else if (c === '\n') endRow();
    else if (c !== '\r') cell += c;
  }
  if (cell || row.length) endRow();
  const more = rows.length > max + 1 || i < s.length;
  const head = rows.shift() ?? [];
  if (more) rows.length = Math.min(rows.length, max);
  const cols = rows.reduce((a, r) => Math.max(a, r.length), head.length);
  while (head.length < cols) head.push('');
  const num = head.map((_, c) => {
    const v = rows.slice(0, 50).map((r) => r[c]).filter(Boolean);
    return v.length > 0 && v.every((x) => /^[-+]?[\d.,\s]+%?$/.test(x) && !/^\d{4}-\d/.test(x));
  });
  return { head, rows, num, more };
}
