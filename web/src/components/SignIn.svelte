<script lang="ts">
  import { LogIn, Eye, EyeOff, CircleAlert, X } from '@lucide/svelte';
  import { signin } from '../lib/layers.svelte';
  import { signedIn } from '../lib/actions';
  import { login, ApiError } from '../lib/api';
  import { pop, fade } from '../lib/motion';

  let { onClose }: { onClose: () => void } = $props();

  let user = $state('');
  let pw = $state('');
  let show = $state(false);
  let busy = $state(false);
  let error = $state('');
  let userEl = $state<HTMLInputElement>();
  let pwEl = $state<HTMLInputElement>();
  let box = $state<HTMLDivElement>();

  $effect(() => {
    if (signin.open) {
      pw = '';
      error = '';
      show = false;
      busy = false;
      // Returning user: name is remembered by the form, so start in the password field.
      queueMicrotask(() => (user ? pwEl : userEl)?.focus());
    }
  });

  function close() {
    if (busy) return;
    signin.open = false;
    onClose();
  }

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (busy) return;
    if (!user.trim()) return void ((error = 'Enter your username.'), userEl?.focus());
    if (!pw) return void ((error = 'Enter your password.'), pwEl?.focus());
    busy = true;
    error = '';
    try {
      await login(user.trim(), pw);
      busy = false;
      signin.open = false;
      onClose();
      await signedIn();
    } catch (err) {
      busy = false;
      const a = err as ApiError;
      error = a.offline ? 'Can’t reach the server. Check your connection and try again.' : a.message;
      pw = '';
      queueMicrotask(() => pwEl?.focus());
    }
  }

  // Keep Tab inside the dialog; Esc closes it.
  function key(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Escape') {
      e.preventDefault();
      close();
    } else if (e.key === 'Tab' && box) {
      const f = [...box.querySelectorAll<HTMLElement>('input, button:not([disabled])')];
      const i = f.indexOf(document.activeElement as HTMLElement);
      const n = e.shiftKey ? (i <= 0 ? f.length - 1 : i - 1) : i === f.length - 1 ? 0 : i + 1;
      e.preventDefault();
      f[n]?.focus();
    }
  }
</script>

{#if signin.open}
  <div class="scrim" onclick={close} role="presentation" in:fade out:fade={{ out: true }}></div>
  <div bind:this={box} class="dlg card" onkeydown={key} role="dialog" aria-modal="true" aria-labelledby="si-h" tabindex="-1"
    in:pop={{ y: 8 }} out:pop={{ out: true, y: 8 }}>
  <form onsubmit={submit} novalidate>
    <header>
      <span class="ic"><LogIn size={18} strokeWidth={1.75} /></span>
      <div>
        <h2 id="si-h">Sign in</h2>
        <p>{signin.reason || 'See the folders your account can open.'}</p>
      </div>
      <button type="button" class="btn sm x" onclick={close} data-tip="Close" data-kbd="Esc" aria-label="Close"><X size={16} /></button>
    </header>

    <label>
      <span>Username</span>
      <input bind:this={userEl} bind:value={user} name="username" autocomplete="username" autocapitalize="none" spellcheck="false"
        aria-invalid={!!error && !user.trim()} disabled={busy} />
    </label>
    <label>
      <span>Password</span>
      <span class="pw">
        <input bind:this={pwEl} bind:value={pw} name="password" type={show ? 'text' : 'password'} autocomplete="current-password"
          aria-invalid={!!error && !!user.trim()} aria-describedby={error ? 'si-err' : undefined} disabled={busy} />
        <button type="button" class="btn sm eye" onclick={() => { show = !show; pwEl?.focus(); }}
          data-tip={show ? 'Hide password' : 'Show password'} aria-label={show ? 'Hide password' : 'Show password'} aria-pressed={show}>
          {#if show}<EyeOff size={16} strokeWidth={1.75} />{:else}<Eye size={16} strokeWidth={1.75} />{/if}
        </button>
      </span>
    </label>

    <div class="err" id="si-err" role="alert">
      {#if error}<span in:fade><CircleAlert size={14} strokeWidth={2} />{error}</span>{/if}
    </div>

    <button class="btn primary go" type="submit" disabled={busy} aria-busy={busy}>
      {#if busy}<span class="spin" aria-hidden="true"></span>Signing in…{:else}Sign in{/if}
    </button>
    <p class="hint">Forgot it? Ask whoever runs this server.</p>
  </form>
  </div>
{/if}

<style>
  .dlg { position: fixed; left: 50%; top: 18vh; translate: -50% 0; width: min(380px, calc(100vw - 32px)); z-index: 85; padding: 20px; outline: none; }
  form { display: grid; gap: 12px; }
  header { display: flex; gap: 12px; align-items: flex-start; margin-bottom: 4px; }
  .ic { width: 36px; height: 36px; border-radius: var(--r3); background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; flex: none; }
  h2 { margin: 0; font-size: 16px; font-weight: 600; }
  header p { margin: 2px 0 0; color: var(--text2); font-size: 13px; }
  header div { flex: 1; min-width: 0; }
  .x { margin: -4px -6px 0 0; }
  label { display: grid; gap: 6px; font-size: 12.5px; color: var(--text2); }
  input { height: 36px; border-radius: var(--r2); border: 1px solid var(--line2); background: var(--surface); color: var(--text); padding: 0 10px; font-size: 14px; width: 100%; }
  input:focus { outline: none; border-color: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  input[aria-invalid='true'] { border-color: var(--danger); }
  input:disabled { opacity: 0.6; }
  .pw { position: relative; display: block; }
  .pw input { padding-right: 40px; }
  .eye { position: absolute; right: 4px; top: 4px; }
  .err { min-height: 18px; font-size: 12.5px; color: var(--danger); }
  .err span { display: flex; gap: 6px; align-items: flex-start; line-height: 1.4; }
  .err :global(svg) { flex: none; margin-top: 2px; }
  .go { height: 36px; justify-content: center; }
  .go:disabled { opacity: 0.8; }
  .spin { width: 14px; height: 14px; border-radius: 50%; border: 2px solid currentColor; border-right-color: transparent; animation: spin 0.7s linear infinite; }
  @keyframes spin { to { transform: rotate(1turn); } }
  @media (prefers-reduced-motion: reduce) { .spin { animation-duration: 2s; } }
  .hint { margin: 0; font-size: 12.5px; color: var(--text3); text-align: center; }
</style>
