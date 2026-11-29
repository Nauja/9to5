/**
 * Official native JS modules used to ship with library `.9t5` files. Native modules
 * are retired; keep an empty map so legacy call sites compile.
 */
export const OFFICIAL_NATIVE_MODULES: Record<string, { name: string; functions: Record<string, never> }> =
  {};
