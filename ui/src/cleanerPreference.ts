// Only the reminder is remembered. The deletion mode is local to each dialog.
const key = "kitstep-confirm-permanent-delete";
export function confirmPermanentDelete() {
  try {
    return window.localStorage.getItem(key) !== "off";
  } catch {
    return true;
  }
}
export function setPermanentReminder(enabled: boolean) {
  window.localStorage.setItem(key, enabled ? "on" : "off");
}
