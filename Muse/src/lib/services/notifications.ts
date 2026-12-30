export const NOTIFICATIONS_KEY = "spot.windows.notifications";

export function notificationsEnabled(): boolean {
  try {
    return localStorage.getItem(NOTIFICATIONS_KEY) !== "off";
  } catch {
    return true; // default on if localStorage unavailable
  }
}

export function setNotificationsEnabled(enabled: boolean): void {
  try {
    localStorage.setItem(NOTIFICATIONS_KEY, enabled ? "on" : "off");
  } catch {
    // ignore storage errors
  }
}

export function initNotifications(): Promise<() => void> {
  return new Promise((resolve) => {
    const cleanup = () => {}; // no-op without playback state integration
    resolve(cleanup);
  });
}
