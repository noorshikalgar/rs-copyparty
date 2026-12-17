<script lang="ts">
  import { HardDrive, Lock, Sun, Moon, LogIn, LogOut } from '@lucide/svelte';
  import { app, go } from '../lib/state.svelte';
  import { sizeText } from '../lib/format';
  import { openSignIn, signOut } from '../lib/actions';

  let { onTheme, dark }: { onTheme: () => void; dark: boolean } = $props();
  const vol = $derived(app.volume);
  const used = $derived(vol?.total && vol.free != null ? (vol.total - vol.free) / vol.total : null);
  const roTip = (name: string) =>
    !app.info?.accounts ? `${name} is read-only` : app.user ? `Your account can only view ${name}` : `Read-only for visitors. Sign in if you have more access.`;
</script>

<aside class="rail" aria-label="Volumes">
  <div class="brand"><span class="logo"><HardDrive size={14} strokeWidth={2.25} /></span>rs-copyparty</div>

  <div class="sec">Volumes</div>
  {#if app.info}
    {#each app.info.volumes as v (v.url)}
      <button class="nav-i" aria-current={v.url === vol?.url} onclick={() => go(v.url)} data-tip={'/' + v.url}>
        <HardDrive size={16} strokeWidth={1.75} />
        <span class="grow">{v.name}</span>
        {#if !v.perms.write && (v.perms.read || v.perms.get)}
          <span class="meta" data-tip={roTip(v.name)}><Lock size={13} strokeWidth={2} />Read-only</span>
        {/if}
      </button>
    {:else}
      <p class="none">{app.user ? 'Your account has no volumes yet.' : 'Nothing is shared with visitors.'}</p>
    {/each}
  {:else}
    <div class="nav-i ghost" aria-hidden="true"><span class="bone"></span></div>
  {/if}

  <div class="foot">
    {#if app.info?.accounts}
      {#if app.user}
        <div class="row who">
          <span class="avatar" aria-hidden="true">{app.user.slice(0, 1).toUpperCase()}</span>
          <span class="grow trunc" data-tip="Signed in as {app.user}">{app.user}</span>
          <button class="btn sm" onclick={signOut} data-tip="Sign out" aria-label="Sign out"><LogOut size={16} strokeWidth={1.75} /></button>
        </div>
      {:else}
        <button class="nav-i row" onclick={() => openSignIn()} data-tip="Sign in to see your folders and upload">
          <LogIn size={16} strokeWidth={1.75} /><span class="grow">Sign in</span>
        </button>
      {/if}
    {/if}
    <button class="nav-i row" onclick={onTheme} data-tip={dark ? 'Switch to light theme' : 'Switch to dark theme'} aria-label={dark ? 'Dark theme, switch to light' : 'Light theme, switch to dark'}>
      {#if dark}<Moon size={16} strokeWidth={1.75} />{:else}<Sun size={16} strokeWidth={1.75} />{/if}
      <span class="grow">{dark ? 'Dark' : 'Light'} theme</span>
    </button>
    {#if vol && vol.total && vol.free != null && used != null}
      <div class="storage" data-tip="{sizeText(vol.total - vol.free)} used of {sizeText(vol.total)} on the disk holding {vol.name}">
        <div class="row1"><span><b>{sizeText(vol.free)}</b> free</span><span>of {sizeText(vol.total)}</span></div>
        <div class="bar" class:low={vol.free / vol.total < 0.1}><i style:width="{Math.round(used * 100)}%"></i></div>
      </div>
    {/if}
  </div>
</aside>

<style>
  .rail { display: flex; flex-direction: column; gap: 2px; padding: 12px 8px; border-right: 1px solid var(--line); min-height: 0; overflow: auto; }
  .brand { display: flex; align-items: center; gap: 8px; padding: 4px 8px 12px; font-weight: 600; letter-spacing: -0.01em; }
  .logo { width: 24px; height: 24px; border-radius: var(--r2); background: var(--accent); color: var(--on-accent); display: grid; place-items: center; }
  .sec { font-size: 12.5px; font-weight: 600; color: var(--text3); padding: 16px 8px 6px; text-transform: uppercase; letter-spacing: 0.04em; }
  .nav-i { display: flex; align-items: center; gap: 10px; height: 32px; padding: 0 8px; border-radius: var(--r2); color: var(--text2); text-align: left; width: 100%; flex: none; }
  .nav-i:hover { background: var(--hover); color: var(--text); }
  .nav-i[aria-current='true'] { background: var(--raise); color: var(--text); }
  .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 12.5px; color: var(--text3); display: flex; gap: 4px; align-items: center; }
  .ghost:hover { background: none; }
  .bone { height: 10px; width: 60%; border-radius: 4px; background: var(--line); }
  .none { margin: 0; padding: 4px 8px; font-size: 12.5px; color: var(--text3); }
  .foot { margin-top: auto; display: flex; flex-direction: column; gap: 2px; padding-top: 8px; border-top: 1px solid var(--line); }
  .who { display: flex; align-items: center; gap: 10px; height: 36px; padding: 0 2px 0 6px; color: var(--text); }
  .avatar { width: 22px; height: 22px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; font-size: 12.5px; font-weight: 600; flex: none; }
  .storage { padding: 8px 8px 4px; }
  .row1 { display: flex; justify-content: space-between; font-size: 12.5px; color: var(--text3); gap: 8px; }
  .row1 b { color: var(--text); font-weight: 500; }
  .bar { height: 4px; border-radius: 2px; background: var(--line); overflow: hidden; margin-top: 8px; }
  .bar > i { display: block; height: 100%; background: var(--text3); border-radius: 2px; }
  .bar.low > i { background: var(--warn); }
</style>
