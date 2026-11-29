import { loadSckRuntime, type CalendarPackage } from '9to5-sck';
import { assetURL } from '../assetURL';

/** Compile a schedule with dependency sources explicitly supplied by the caller. */
export async function compileSource(
  text: string,
  schedules: Record<string, string> = {},
): Promise<CalendarPackage> {
  const sck = await loadSckRuntime(assetURL('wasm/nineto5_sck.js'));
  return sck.compileSchedule(text, schedules);
}
