// Human-readable byte sizes for sweep figures (binary units, one decimal).
const UNITS = ["KiB", "MiB", "GiB", "TiB", "PiB"] as const;

export function formatReclaimedBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${UNITS[unit]}`;
}
