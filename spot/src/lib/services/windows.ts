// Windows integration preferences (M9).

export const NOTIFICATIONS_KEY = "spot.windows.notifications";

/** True when notifications are enabled (localStorage toggle). */
export function notificationsEnabled(): boolean {
  return localStorage.getItem(NOTIFICATIONS_KEY) !== "off";
}

/** Persist the notification preference. `"on"` or `"off"`. */
export function setNotificationsEnabled(enabled: boolean): void {
  localStorage.setItem(NOTIFICATIONS_KEY, enabled ? "on" : "off");
}
