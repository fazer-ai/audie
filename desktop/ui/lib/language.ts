// "pt-BR" is "pt": a voice of either region reads the language.
export function baseLanguage(code: string): string {
  return code.split("-")[0]?.toLowerCase() ?? code;
}

// The name of a language, in the language of the app: "Português", "Inglês (Estados Unidos)".
export function languageName(code: string, locale: string): string {
  const name = new Intl.DisplayNames([locale], { type: "language" }).of(code);
  return name ? name.charAt(0).toLocaleUpperCase(locale) + name.slice(1) : code;
}
