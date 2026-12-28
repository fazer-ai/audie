#!/usr/bin/env bun
import { mkdir, mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

// NOTE: #370. The key runs to the end of the line, whatever it contains (a `/`, a space in a
// natural-language key): the parser prints nothing after it. Matched on output stripped of ANSI codes,
// since the non-silent run forces color.
const CONFLICT_PATTERN = /Found same keys with different values: ([^\r\n]+)/g;
const BINARY = "./node_modules/.bin/i18next";

// The locale catalogs the parser maintains, per config. Kept in sync with the `output`/`locales`
// of i18next-parser{,.desktop}.config.cjs. The staging dance below writes through these.
const EXTRACT_GROUPS = [
  {
    label: "client",
    configPath: "i18next-parser.config.cjs",
    realDir: "src/client/locales",
  },
  {
    label: "desktop",
    configPath: "i18next-parser.desktop.config.cjs",
    realDir: "desktop/ui/locales",
  },
] as const;
const EXTRACT_LOCALES = ["en", "pt-BR"] as const;
const SOURCE_LOCALE = "en";

async function readIfExists(path: string): Promise<string | null> {
  const file = Bun.file(path);
  return (await file.exists()) ? file.text() : null;
}

export type I18nExtractConfig = { label: string; configPath: string };

export type I18nExtractResult = {
  exitCode: number;
  conflicts: Array<{ label: string; key: string }>;
  subprocessFailed: boolean;
};

// NOTE: #1047. The configs run at once, each in a process of its own, and are reported in the order of
// the list once all have ended, so what one prints never lands inside what another does.
export async function runI18nExtract(
  configs: I18nExtractConfig[],
  opts: { silent?: boolean; env?: Record<string, string> } = {},
): Promise<I18nExtractResult> {
  const conflicts: I18nExtractResult["conflicts"] = [];
  let subprocessFailed = false;

  const runs = await Promise.all(
    configs.map(async ({ label, configPath }) => {
      const proc = Bun.spawn([BINARY, "--config", configPath], {
        stdout: "pipe",
        stderr: "pipe",
        env: {
          ...process.env,
          FORCE_COLOR: opts.silent ? "0" : "1",
          ...opts.env,
        },
      });
      const [stdout, stderr, exitCode] = await Promise.all([
        new Response(proc.stdout).text(),
        new Response(proc.stderr).text(),
        proc.exited,
      ]);
      return { label, stdout, stderr, exitCode };
    }),
  );

  for (const { label, stdout, stderr, exitCode } of runs) {
    if (!opts.silent) {
      process.stdout.write(stdout);
      process.stderr.write(stderr);
    }
    if (exitCode !== 0) {
      subprocessFailed = true;
      // NOTE: silent hides the parser's chatter, not a failure: a pass that broke has to say why.
      if (opts.silent) process.stderr.write(stdout + stderr);
    }

    const seen = new Set<string>();
    for (const match of Bun.stripANSI(`${stdout}\n${stderr}`).matchAll(
      CONFLICT_PATTERN,
    )) {
      const key = match[1];
      if (!key || seen.has(key)) continue;
      seen.add(key);
      conflicts.push({ label, key });
    }
  }

  if (conflicts.length > 0 && !opts.silent) {
    console.error(
      "\n\x1b[31mError:\x1b[0m i18n keys have conflicting default values:",
    );
    for (const { label, key } of conflicts) {
      console.error(`  - [${label}] ${key}`);
    }
    console.error(
      "\nEach key must use the same default value at every call site. Align the defaults, or use distinct keys.",
    );
  }

  return {
    exitCode: conflicts.length > 0 || subprocessFailed ? 1 : 0,
    conflicts,
    subprocessFailed,
  };
}

export type ExtractGroup = {
  label: string;
  configPath: string;
  realDir: string;
};

// NOTE: ONE function for both modes, because they decide the same thing. `--check` asks which
// catalogs are stale and the write path asks which it must rewrite, and that is the same
// comparison; written twice, a check drifts into passing on a file the extract would rewrite. A
// staged catalog that does not exist is skipped in both modes: the parser did not produce it (a
// locale the config does not list), so nothing is known about the real file and deleting it on that
// basis would throw away a catalog on a config typo.
export async function applyStagedCatalogs(
  staging: string,
  groups: readonly ExtractGroup[],
  locales: readonly string[],
  opts: { check?: boolean } = {},
): Promise<{ changed: number; diverged: string[] }> {
  let changed = 0;
  const diverged: string[] = [];
  for (const g of groups) {
    for (const loc of locales) {
      const staged = await readIfExists(join(staging, g.label, `${loc}.json`));
      if (staged === null) continue;
      const realPath = join(g.realDir, `${loc}.json`);
      if (staged === (await readIfExists(realPath))) continue;
      diverged.push(realPath);
      if (opts.check) continue;
      await Bun.write(realPath, staged);
      changed++;
    }
  }
  return { changed, diverged };
}

type Catalog = { [key: string]: string | Catalog };

// NOTE: #363. Which entries are plural forms the parser generated is the parser's to say, never the
// spelling of a key alone: `literals` is one more run with plural expansion off (`I18N_FALLBACKS_ONLY`
// turns the configs' `pluralSeparator` off), where a counted call comes back only under its base key
// and every literal key under its own name. An entry is a generated plural form when that run lacks it
// and has its base key (`count` for `count_one`, `rank` for `rank_ordinal_other`); anything else is a
// literal and follows its fallback, including the children of a key that run collapsed into a string.
// Of the generated forms only `_other` follows, taking the exact value the normal run gave it, which
// honours a `defaultValue_other`; `_one` and the other forms keep the catalog's value, since a singular
// written there by hand is the only way to get one without `defaultValue_one`, and taking the plural
// fallback would turn it into "1 meetings". A form the call declares itself (`defaultValue_one`) is
// refused by lint instead (`no-plural-form-default.grit`, #365): telling it from the one the parser
// duplicates means reading through a catalog merge that keeps one value per key, see docs/i18n.md.
const PLURAL_FORM = /^(.+?)_(?:ordinal_)?(?:zero|one|two|few|many|other)$/;
const OTHER_FORM = /_other$/;

function takeFallbacks(
  staged: Catalog,
  fallbacks: Catalog,
  literals: Catalog | undefined,
): boolean {
  let changed = false;
  for (const [key, fallback] of Object.entries(fallbacks)) {
    const current = staged[key];
    if (typeof fallback === "string") {
      const base = key.match(PLURAL_FORM)?.[1];
      const generated =
        typeof literals?.[key] !== "string" &&
        base !== undefined &&
        typeof literals?.[base] === "string";
      if (generated && !OTHER_FORM.test(key)) continue;
      if (fallback && typeof current === "string" && current !== fallback) {
        staged[key] = fallback;
        changed = true;
      }
    } else if (current && typeof current === "object") {
      const nested = literals?.[key];
      changed =
        takeFallbacks(
          current,
          fallback,
          typeof nested === "object" ? nested : undefined,
        ) || changed;
    }
  }
  return changed;
}

// NOTE: #361. English is the source language, so the fallback in `t("key", "fallback")` is the
// copy and the English catalog only mirrors it. The parser merges against the existing catalog and
// keeps every value already there, which left an edited fallback's old sentence in `en.json` with
// nothing failing. `fallbacks` is a run of the parser with nothing to merge against, so every value
// in it is the fallback the code declares, and the SEED of the source locale takes those over its own
// before the real run. Aligning the seed rather than the output is deliberate: the parser then
// writes the file with its own serializer (it escapes non-printable characters such as a
// nonbreaking space), so nothing here competes with it over the bytes. A key with no fallback
// (empty in `fallbacks`) keeps what the catalog has, and the other locales are never touched: their
// old translation is still better than English in their place. Done before the comparison both
// modes share, so `--check` sees it without a check of its own.
export async function alignSourceSeeds(
  staging: string,
  dirs: { fallbacks: string; literals: string },
  groups: readonly Pick<ExtractGroup, "label">[],
  sourceLocale: string,
): Promise<void> {
  for (const g of groups) {
    const seedPath = join(staging, g.label, `${sourceLocale}.json`);
    const seed = await readIfExists(seedPath);
    const file = `${g.label}/${sourceLocale}.json`;
    const fallbacks = await readIfExists(join(dirs.fallbacks, file));
    const literals = await readIfExists(join(dirs.literals, file));
    if (seed === null || fallbacks === null || literals === null) continue;
    const catalog = JSON.parse(seed) as Catalog;
    if (
      takeFallbacks(
        catalog,
        JSON.parse(fallbacks) as Catalog,
        JSON.parse(literals) as Catalog,
      )
    ) {
      await Bun.write(seedPath, JSON.stringify(catalog));
    }
  }
}

// NOTE: the same word in both languages, on purpose. Anything else that is equal was never translated:
// the parser writes the English default into pt-BR for a key it lacks.
const SAME_IN_BOTH = new Set(["fazer.ai audie", "{{speed}}x", "Zoom"]);

async function untranslatedTexts(staging: string): Promise<string[]> {
  const en = await readIfExists(join(staging, "desktop", "en.json"));
  const ptBR = await readIfExists(join(staging, "desktop", "pt-BR.json"));
  if (en === null || ptBR === null) return [];
  const english = new Map(leaves(JSON.parse(en)));
  return leaves(JSON.parse(ptBR))
    .filter(
      ([key, text]) => english.get(key) === text && !SAME_IN_BOTH.has(text),
    )
    .map(([key]) => key);
}

function leaves(node: unknown, path = ""): [string, string][] {
  if (typeof node === "string") return [[path, node]];
  return Object.entries(node as object).flatMap(([key, value]) =>
    leaves(value, path ? `${path}.${key}` : key),
  );
}

// Runs the parser against a STAGING dir, then copies each catalog back to its real path ONLY when
// the content changed. i18next-parser rewrites every output file on each run (bumping its mtime)
// even when nothing changed; since the dev server (`bun --hot`) imports desktop/ui/locales/*.json, a
// no-op extract during `bun check`/pre-commit would needlessly hot-reload it. Writing the real file
// only on a genuine change keeps the watcher quiet on no-ops AND still reloads when translations
// actually change. The parser merges against the EXISTING catalog (`defaultValue` reads the prior
// value), so the staging dir is seeded with the current real files before the run.
async function runI18nExtractCli(opts: { check?: boolean } = {}): Promise<{
  exitCode: number;
  changed: number;
  diverged: string[];
  untranslated: string[];
}> {
  const staging = await mkdtemp(join(tmpdir(), "i18n-extract-"));
  const fallbacksDir = await mkdtemp(join(tmpdir(), "i18n-fallbacks-"));
  const literalsDir = await mkdtemp(join(tmpdir(), "i18n-literals-"));
  try {
    const configs = EXTRACT_GROUPS.map((g) => ({
      label: g.label,
      configPath: g.configPath,
    }));
    const [fallbacks, literals] = await Promise.all([
      runI18nExtract(configs, {
        silent: true,
        env: { I18N_STAGING_DIR: fallbacksDir },
      }),
      runI18nExtract(configs, {
        silent: true,
        env: { I18N_STAGING_DIR: literalsDir, I18N_FALLBACKS_ONLY: "1" },
      }),
    ]);
    for (const g of EXTRACT_GROUPS) {
      await mkdir(join(staging, g.label), { recursive: true });
      for (const loc of EXTRACT_LOCALES) {
        const current = await readIfExists(join(g.realDir, `${loc}.json`));
        if (current !== null) {
          await Bun.write(join(staging, g.label, `${loc}.json`), current);
        }
      }
    }
    // NOTE: a conflict in the normal run leaves no single fallback to align to, and the real pass
    // reports it itself. The literals run only answers membership, and collapsing plurals can make a
    // cardinal and an ordinal call on one key "conflict" there, so only its outright failure counts.
    if (fallbacks.exitCode === 0 && !literals.subprocessFailed) {
      await alignSourceSeeds(
        staging,
        { fallbacks: fallbacksDir, literals: literalsDir },
        EXTRACT_GROUPS,
        SOURCE_LOCALE,
      );
    }
    const result = await runI18nExtract(configs, {
      env: { I18N_STAGING_DIR: staging },
    });
    const untranslated = await untranslatedTexts(staging);
    const applied = await applyStagedCatalogs(
      staging,
      EXTRACT_GROUPS,
      EXTRACT_LOCALES,
      opts,
    );
    return {
      exitCode:
        result.exitCode ||
        fallbacks.exitCode ||
        (literals.subprocessFailed ? 1 : 0),
      ...applied,
      untranslated,
    };
  } finally {
    await rm(staging, { recursive: true, force: true });
    await rm(fallbacksDir, { recursive: true, force: true });
    await rm(literalsDir, { recursive: true, force: true });
  }
}

// NOTE: two modes because local and CI want opposite things, and the difference is whether repairing
// is useful. LOCALLY it is the point: `bun check` rewrites a stale catalog and the developer commits
// the result, which is why the default stays the writing one. In CI it is a lie, because that job
// runs this and then the test suite in ONE tree: a stale COMMITTED catalog gets repaired on disk and
// the suite then asserts against the repaired file, so the run goes green over a state the commit
// does not have -- and the commit is what the Docker image ships. `--check` is the spelling for a
// place that must judge the tree rather than fix it. The repair is one command away either way, and
// the message names it.
if (import.meta.main) {
  const check = process.argv.includes("--check");
  const { exitCode, changed, diverged, untranslated } = await runI18nExtractCli(
    {
      check,
    },
  );
  if (untranslated.length > 0) {
    console.error(
      `\n\x1b[31mError:\x1b[0m ${untranslated.length} text(s) have no pt-BR translation (the value in desktop/ui/locales/pt-BR.json is the English one):`,
    );
    for (const key of untranslated) console.error(`  - ${key}`);
    console.error("\nTranslate them in desktop/ui/locales/pt-BR.json.");
  }
  const untranslatedCode = untranslated.length > 0 ? 1 : 0;

  if (check) {
    if (diverged.length > 0) {
      console.error(
        `\n\x1b[31mError:\x1b[0m ${diverged.length} locale file(s) are out of date:`,
      );
      for (const path of diverged) console.error(`  - ${path}`);
      console.error(
        "\nRun `bun i18n:extract` and commit the changes. Nothing was written.",
      );
    } else {
      console.log("i18n-check: locale files are up to date");
    }
    process.exit(diverged.length > 0 ? 1 : exitCode || untranslatedCode);
  }

  console.log(
    changed > 0
      ? `i18n-extract: ${changed} locale file(s) updated`
      : "i18n-extract: no changes (real catalogs untouched)",
  );
  process.exit(exitCode || untranslatedCode);
}
