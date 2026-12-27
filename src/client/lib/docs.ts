// NOTE: #798, the link from a screen to its guide on the docs site (docs/help-and-tooltips.md, "Links
// to the guides"). Off until the project's guides are published: the template publishes none, and a
// link that opens a 404 is worse than no link. A project whose guides are on the docs site sets
// DOCS_SITE to where they live, `<origin>/docs/<product>/<page>` in Portuguese (the site's default
// language) and `<origin>/en/docs/<product>/<page>` in English, the layout collab links to.
export interface DocsSite {
  origin: string;
  product: string;
}

export const DOCS_SITE: DocsSite | null = null;

// NOTE: the page of each screen's guide on the docs site, by its path under the product. They are the
// template's pages in docs/site/, without `.mdx`; a project whose site names a page differently
// (collab's MCP guide is `guides/agents-and-mcp`) writes its own path here, and one that publishes
// no guide for a screen sets it to null, which leaves that screen with no link.
export type DocsGuide = string | null;

export const DOCS_GUIDES: Record<"signIn" | "mcp" | "bugReports", DocsGuide> = {
  signIn: "guides/sign-in",
  mcp: "guides/mcp",
  bugReports: "guides/bug-reports",
};

// NOTE: Portuguese has no prefix on the site, and any interface language other than Portuguese
// opens the English page. Null with no docs site or no page for the guide, and then no link renders.
export function docsUrl(
  guide: DocsGuide,
  language: string | undefined,
  site: DocsSite | null = DOCS_SITE,
): string | null {
  if (!site || !guide) return null;
  const locale = (language ?? "").toLowerCase().startsWith("pt") ? "" : "/en";
  return `${site.origin.replace(/\/+$/, "")}${locale}/docs/${site.product}/${guide}`;
}
