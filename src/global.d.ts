// Ambient declaration so global CSS side-effect imports (e.g. in pages/_app.tsx) type-check under
// verbatimModuleSyntax. Next's webpack handles the actual CSS bundling.
declare module '*.css';
