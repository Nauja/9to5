import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { describe, it, expect } from 'vitest';
import { createMachine } from '../calendar';
import { byteOfDay, weekdayOf } from '../calendar';
import { parseSchedule } from '../examples';
import { labelTable, labelsFromEntries } from './programs';
import { loadModule } from './modules';

const read = (rel: string) => readFileSync(fileURLToPath(new URL(rel, import.meta.url)), 'utf8');

describe('Native demo (module + sample, end to end)', () => {
  it('the demo module computes Fibonacci(10) for the Native demo sample', async () => {
    // Load public/modules/demo.js exactly as the app would (here via a data: URL, no network).
    const demoSrc = read('../../public/modules/demo.js');
    const demo = await loadModule('data:text/javascript,' + encodeURIComponent(demoSrc));
    // The sample's own module is the current owner: a bare `call fib` resolves it.
    const natives = (_day: number, _lib: string | undefined, name: string) => demo.functions[name];

    const ex = await parseSchedule(read('../../public/examples/native-demo.9t5'), 'native-demo');
    expect(ex.module).toBe('/modules/demo.js');

    // Build at the example's own Monday so events and its absolute labels stay aligned.
    const monday = (ex.firstDay ?? 0) - weekdayOf(ex.firstDay ?? 0);
    const program = ex.build(monday);
    const labels = labelTable(labelsFromEntries(ex.labels ?? []));
    const start = Math.min(...[...program.keys()]);

    const done = createMachine(program, start, labels, '', natives);
    done.run();
    expect(done.status).toBe('halted');
    expect(done.output.join('')).toBe('55'); // fib(10)
    const regDay = labels.get('reg')!;
    expect(byteOfDay(done.calendar, regDay)).toBe(55);
  });
});
