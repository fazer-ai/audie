// NOTE: when I18N_STAGING_DIR is set (by scripts/i18n-extract.ts), the parser writes to a staging
// dir instead of the real locales. The script then copies a catalog back ONLY if its content
// changed, so a no-op extract never touches the real files (and never hot-reloads the dev server).
const staging = process.env.I18N_STAGING_DIR;

module.exports = {
  locales: ["en", "pt-BR"],
  output: staging
    ? `${staging}/desktop/$LOCALE.json`
    : "desktop/ui/locales/$LOCALE.json",
  input: ["desktop/ui/**/*.{ts,tsx}"],
  defaultNamespace: "translation",
  keySeparator: ".",
  namespaceSeparator: ":",
  contextSeparator: "_",
  // NOTE: scripts/i18n-extract.ts sets I18N_FALLBACKS_ONLY for its fallback run, where a plural call has
  // to come back under its base key so the script can tell it from a literal key (#363).
  pluralSeparator: process.env.I18N_FALLBACKS_ONLY ? false : "_",
  createOldCatalogs: false,
  defaultValue: (_locale, _namespace, _key, value) => value || "",
  keepRemoved: false,
  lexers: {
    ts: ["JavascriptLexer"],
    tsx: ["JsxLexer"],
  },
  lineEnding: "lf",
  sort: true,
  verbose: true,
};
