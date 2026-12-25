// "Install as an app": Chrome and Edge hand us a prompt to show later; iPhones only have a menu entry to point at.
import { shareId } from './api';
import { toast } from './layers.svelte';
import { MonitorSmartphone } from '@lucide/svelte';

type Prompt = Event & { prompt: () => Promise<void>; userChoice: Promise<{ outcome: string }> };
let saved: Prompt | null = null;

const standalone = matchMedia('(display-mode: standalone)').matches || !!(navigator as { standalone?: boolean }).standalone;
const ios = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);

export const install = $state({
  /** ready: one click does it · ios: show where the entry is · insecure: browsers only allow it over https · none: hide */
  how: (standalone || shareId ? 'none' : ios ? 'ios' : !isSecureContext ? 'insecure' : 'none') as 'ready' | 'ios' | 'insecure' | 'none',
});
export const INSTALL_HINT = {
  ready: 'Its own icon and window, without the browser around it',
  ios: 'In Safari, tap Share, then “Add to Home Screen”',
  insecure: 'Browsers allow this only when the address starts with https://',
  none: '',
};

if (!shareId) {
  addEventListener('beforeinstallprompt', (e) => {
    e.preventDefault();
    saved = e as Prompt;
    install.how = 'ready';
  });
  addEventListener('appinstalled', () => {
    saved = null;
    install.how = 'none';
  });
}

export async function installApp() {
  if (!saved) return void toast(INSTALL_HINT[install.how] + '.', { icon: MonitorSmartphone, ms: 9000 });
  const p = saved;
  await p.prompt();
  if ((await p.userChoice).outcome === 'accepted') {
    saved = null;
    install.how = 'none';
  }
}
