/**
 * Native ES-module loading is retired. Kept as a stub so the editor
 * store can deny `module:` headers without fetching remote code.
 */
export async function loadModule(url: string): Promise<never> {
  throw new Error(
    `Native modules are not supported (refusing to load ${url}).`,
  );
}
