// Update check: once shortly after start, then every 12 hours while the app runs. A newer
// version shows a banner; installing waits for the user's click.
import { api, type UpdateInfo } from './api';

const EVERY = 12 * 3600 * 1000;

class Updates {
  info = $state<UpdateInfo | null>(null);
  checking = $state(false);
  /** Last check's outcome when it was started by hand: 'none' (up to date) or an error message. */
  result = $state<'none' | string | null>(null);
  installing = $state(false);
  got = $state(0);
  total = $state<number | null>(null);
  dismissed = $state(false);

  async check(byHand = false) {
    if (this.checking || this.installing) return;
    this.checking = true;
    if (byHand) this.result = null;
    try {
      this.info = await api.checkUpdate();
      if (byHand) this.result = this.info ? null : 'none';
      if (byHand && this.info) this.dismissed = false;
    } catch (e) {
      // Automatic checks fail quietly (offline, GitHub down); a check by hand says why.
      if (byHand) this.result = String(e);
    } finally {
      this.checking = false;
    }
  }

  async install() {
    if (this.installing) return;
    this.installing = true;
    this.result = null;
    const off = await api.onUpdateProgress((got, total) => { this.got = got; this.total = total; });
    try {
      await api.installUpdate(); // the installer closes and restarts the app
    } catch (e) {
      this.result = String(e);
      this.installing = false;
    } finally {
      off();
    }
  }

  start() {
    const first = setTimeout(() => void this.check(), 5000);
    const again = setInterval(() => void this.check(), EVERY);
    return () => { clearTimeout(first); clearInterval(again); };
  }
}

export const updates = new Updates();
