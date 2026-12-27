import i18n from "@/client/lib/i18n";
import en from "@/desktop/locales/en.json";
import ptBR from "@/desktop/locales/pt-BR.json";

// The template's catalog has the texts of its components, and this one the texts of the app.
i18n.addResourceBundle("en", "translation", en, true, true);
i18n.addResourceBundle("pt-BR", "translation", ptBR, true, true);

export default i18n;
