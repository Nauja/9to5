import { describe, it, expect } from 'vitest';
import { loadModule } from './modules';

describe('loadModule', () => {
  it('imports and validates a module from a URL', async () => {
    // A data: URL is a real ES module the bundler-free dynamic import can load — no network.
    const url = 'data:text/javascript,export default { name: "demo", functions: { ping: () => {} } }';
    const m = await loadModule(url);
    expect(m.name).toBe('demo');
    expect(typeof m.functions.ping).toBe('function');
  });

  it('rejects a module whose default export is malformed', async () => {
    const url = 'data:text/javascript,export default { name: "bad" }'; // no functions
    await expect(loadModule(url)).rejects.toThrow(/functions/);
  });
});
