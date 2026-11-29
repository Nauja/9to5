// Maps the clock slider's track position (0..TRACK_MAX) to a tick delay in ms
// and back. The track has discrete snap zones at the slow end (1h..1m), a
// logarithmic free region (1s..40ms), and an "instant" zone at the right end.

export const INSTANT = 0; // sentinel speedMs: tick with the minimum possible delay
export const TRACK_MAX = 1000;

// Snap speeds (ms) and the track position each snap zone ends at / centers on.
const HOUR = 3_600_000;
const HALF_HOUR = 1_800_000;
const TEN_MIN = 600_000;
const ONE_MIN = 60_000;

// Free region: logarithmic between FREE_SLOW (slow, left) and FREE_FAST (fast, right).
const FREE_SLOW = 1000; // 1s
const FREE_FAST = 40; // ms
const FREE_START = 270; // track position where the free region begins (== FREE_SLOW)
const FREE_END = 900; // track position where the free region ends (== FREE_FAST)
const FREE_SPAN = FREE_END - FREE_START;
const LOG_RATIO = Math.log(FREE_FAST / FREE_SLOW);

// Fast-end snap speeds (ms) and the track position each zone ends at / centers on — mirrors the
// slow end's fixed zones, so the last stretch before "instant" isn't one big jump.
const MS40 = FREE_FAST; // 40ms; the free region's own fast endpoint, kept as a named fixed stop
const MS20 = 20;
const MS10 = 10;

export function posToSpeed(pos: number): number {
  if (pos < 60) return HOUR;
  if (pos < 130) return HALF_HOUR;
  if (pos < 200) return TEN_MIN;
  if (pos < FREE_START) return ONE_MIN;
  if (pos <= FREE_END) {
    const f = (pos - FREE_START) / FREE_SPAN; // 0 at slow end, 1 at fast end
    const ms = FREE_SLOW * Math.exp(LOG_RATIO * f);
    return Math.min(FREE_SLOW, Math.max(FREE_FAST, Math.round(ms)));
  }
  if (pos < 925) return MS40;
  if (pos < 950) return MS20;
  if (pos < 975) return MS10;
  return INSTANT;
}

export function speedToPos(speedMs: number): number {
  if (speedMs === INSTANT) return TRACK_MAX;
  if (speedMs >= HOUR) return 0;
  if (speedMs >= HALF_HOUR) return 95;
  if (speedMs >= TEN_MIN) return 165;
  if (speedMs >= ONE_MIN) return 235;
  if (speedMs <= MS10) return 962;
  if (speedMs <= MS20) return 937;
  if (speedMs <= MS40) return 912;
  const clamped = Math.min(FREE_SLOW, Math.max(FREE_FAST, speedMs));
  const f = Math.log(clamped / FREE_SLOW) / LOG_RATIO;
  return Math.round(FREE_START + f * FREE_SPAN);
}

// Snap-point markers for the slider UI. Each `pos` matches the zone center that
// speedToPos returns, so a mark sits exactly under the thumb when selected.
export const SPEED_MARKS: { label: string; pos: number }[] = [
  { label: '1h', pos: 0 },
  { label: '30m', pos: 95 },
  { label: '10m', pos: 165 },
  { label: '1m', pos: 235 },
  { label: '40ms', pos: 912 },
  { label: '20ms', pos: 937 },
  { label: '10ms', pos: 962 },
  { label: 'instant', pos: TRACK_MAX },
];

export function formatSpeed(speedMs: number): string {
  if (speedMs === INSTANT) return 'instant';
  if (speedMs >= HOUR) return '1h';
  if (speedMs >= HALF_HOUR) return '30m';
  if (speedMs >= TEN_MIN) return '10m';
  if (speedMs >= ONE_MIN) return '1m';
  if (speedMs >= 1000) return `${(speedMs / 1000).toFixed(2)}s`;
  return `${speedMs}ms`;
}
