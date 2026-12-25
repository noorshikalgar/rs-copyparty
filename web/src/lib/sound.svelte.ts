// "Louder": films are mixed far quieter than YouTube (speech around -27 LUFS against -14), and the volume ends at 100 %.
// This lifts quiet sound by about 11 dB and holds loud scenes where they were. Off until asked for, then remembered.
const KEY = 'rcp.louder';
function saved() {
  try {
    return localStorage.getItem(KEY) === '1';
  } catch {
    return false;
  }
}
export const sound = $state({ louder: saved() });
export function toggleLouder() {
  sound.louder = !sound.louder;
  try {
    localStorage.setItem(KEY, sound.louder ? '1' : '0');
  } catch {
    /* until the page is closed, then */
  }
}

const db = (n: number) => 10 ** (n / 20);
/** One for the page: browsers allow only a few. */
let ctx: AudioContext | null = null;

function chain(c: AudioContext, el: HTMLMediaElement) {
  const src = c.createMediaElementSource(el);
  // The volume of the element is applied before the source, where the compressor would take it back.
  // So it is undone first and put on again at the end.
  const undo = new GainNode(c);
  const even = new DynamicsCompressorNode(c, { threshold: -34, knee: 20, ratio: 3, attack: 0.01, release: 0.4 });
  const lift = new GainNode(c, { gain: db(9) });
  const limit = new DynamicsCompressorNode(c, { threshold: -6, knee: 0, ratio: 20, attack: 0.001, release: 0.1 });
  const vol = new GainNode(c);
  const setVolume = () => {
    undo.gain.value = el.volume > 0 ? 1 / el.volume : 1;
    vol.gain.value = el.volume * db(-2);
  };
  setVolume();
  el.addEventListener('volumechange', setVolume);
  undo.connect(even).connect(lift).connect(limit).connect(vol).connect(c.destination);
  return {
    route(on: boolean) {
      src.disconnect();
      src.connect(on ? undo : c.destination);
    },
    end() {
      el.removeEventListener('volumechange', setVolume);
      src.disconnect();
      vol.disconnect();
    },
  };
}

/** `use:loudness` on a video or audio element. Without "Louder" the element is never touched. */
export function loudness(el: HTMLMediaElement) {
  let wired: ReturnType<typeof chain> | null = null;
  let gone = false;
  // A phone call or the lock screen stops the sound engine; playing again wakes it.
  const wake = () => {
    if (wired && ctx?.state !== 'running') void ctx?.resume().catch(() => {});
  };
  el.addEventListener('play', wake);
  $effect(() => {
    const on = sound.louder;
    if (wired) return wired.route(on);
    if (!on || !window.AudioContext) return;
    ctx ??= new AudioContext();
    // An element on a sleeping engine is silent: hand it over only once the engine runs.
    void ctx.resume().then(() => {
      if (gone || wired || !sound.louder || ctx!.state !== 'running') return;
      wired = chain(ctx!, el);
      wired.route(true);
    }).catch(() => {});
  });
  return {
    destroy() {
      gone = true;
      el.removeEventListener('play', wake);
      wired?.end();
    },
  };
}
