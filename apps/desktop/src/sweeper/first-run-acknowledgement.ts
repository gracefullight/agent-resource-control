// Local memory of the first-run usage-statistics choice. The choice itself
// lives in the daemon (`telemetry.enabled`); this only remembers that the
// startup panel was answered so it is not presented again on relaunch.
export const FIRST_RUN_STORAGE_KEY = "arc.firstRun.v1";
const ACKNOWLEDGED = "acknowledged";

export type FirstRunStorage = Pick<Storage, "getItem" | "setItem">;

export function defaultFirstRunStorage(): FirstRunStorage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

export function isFirstRunAcknowledged(
  storage: FirstRunStorage | null,
): boolean {
  try {
    return storage?.getItem(FIRST_RUN_STORAGE_KEY) === ACKNOWLEDGED;
  } catch {
    return false;
  }
}

export function rememberFirstRunAcknowledged(
  storage: FirstRunStorage | null,
): void {
  try {
    storage?.setItem(FIRST_RUN_STORAGE_KEY, ACKNOWLEDGED);
  } catch {
    // Unwritable storage only means the panel is shown again next launch.
  }
}
