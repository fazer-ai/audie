fn main() {
    // ONNX Runtime's prebuilt CoreML code calls ___isPlatformVersionAtLeast
    // from clang's runtime library. std defines it too, but LTO drops that
    // copy (rust-lang/rust#164915, pykeio/ort#681), so link clang's runtime.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-fapple-link-rtlib");
    }
    generate_tray_translations();

    tauri_build::build();
    copy_resources_to_the_profile_dir();
}

/// tauri-build copies `bundle.resources` to the third ancestor of OUT_DIR,
/// which was the profile dir (`target/debug`) under cargo's old build
/// layout, `target/debug/build/<pkg>-<hash>/out`. Since cargo 1.100 the
/// layout is `target/debug/build/<pkg>/<hash>/out` for good, so the copy
/// lands in `target/debug/build/resources`, while a dev or `cargo run`
/// binary looks for its resources next to itself. The tray icon then fails
/// to load and the espeak-ng of the resources is not found. This puts the
/// copy where the binary looks. Under the old layout, or once tauri-build
/// finds the right folder, the third ancestor is no longer `build` and
/// nothing is done. A `build.build-dir` set apart from the target dir is
/// not covered: cargo tells a build script nothing about the target dir.
fn copy_resources_to_the_profile_dir() {
    use std::path::{Path, PathBuf};

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let Some(guess) = out_dir.ancestors().nth(3) else {
        return;
    };
    if guess.file_name().is_none_or(|name| name != "build") {
        return;
    }
    let Some(profile_dir) = guess.parent() else {
        return;
    };
    let source = Path::new("resources");
    let target = profile_dir.join("resources");
    println!("cargo:rerun-if-changed=resources");
    // A target that is the source itself (a symlink to it, as the manual
    // workaround made) must not be copied onto: the copy would truncate
    // the source files.
    if let (Ok(a), Ok(b)) = (source.canonicalize(), target.canonicalize()) {
        if a == b {
            return;
        }
    }
    copy_tree(source, &target)
        .unwrap_or_else(|e| panic!("copying {} to {}: {e}", source.display(), target.display()));
}

/// Makes `to` a copy of the tree `from`: files whose bytes differ are
/// copied, and entries `from` no longer has are removed, so a resource
/// taken out of `resources/` (a staged espeak-ng, say) does not linger.
/// A symlink in `to` (the manual workaround pointed one at a checkout's
/// `resources/`) is replaced, never followed, so a shared target dir can
/// not write into another checkout.
fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    unlink_if_symlink(to)?;
    std::fs::create_dir_all(to)?;
    let mut kept = std::collections::HashSet::new();
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        kept.insert(entry.file_name());
        if std::fs::metadata(&src)?.is_dir() {
            if std::fs::symlink_metadata(&dst).is_ok_and(|m| !m.is_dir()) {
                std::fs::remove_file(&dst)?;
            }
            copy_tree(&src, &dst)?;
            continue;
        }
        unlink_if_symlink(&dst)?;
        if std::fs::symlink_metadata(&dst).is_ok_and(|m| m.is_dir()) {
            std::fs::remove_dir_all(&dst)?;
        }
        let same =
            std::fs::read(&dst).is_ok_and(|old| std::fs::read(&src).is_ok_and(|new| old == new));
        if !same {
            std::fs::copy(&src, &dst)?;
        }
    }
    for entry in std::fs::read_dir(to)? {
        let entry = entry?;
        if kept.contains(&entry.file_name()) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            std::fs::remove_dir_all(entry.path())?;
        } else {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Removes `path` when it is a symlink (the link, not what it points to).
fn unlink_if_symlink(path: &std::path::Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        // A directory symlink on Windows goes with remove_dir.
        std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path))?;
    }
    Ok(())
}

/// Generate tray menu translations from frontend locale files.
///
/// Source of truth: src/i18n/locales/*/translation.json
/// The English "tray" section defines the struct fields.
fn generate_tray_translations() {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    let out_dir = std::env::var("OUT_DIR").unwrap();
    let locales_dir = Path::new("../src/i18n/locales");

    println!("cargo:rerun-if-changed=../src/i18n/locales");

    // Collect all locale translations
    let mut translations: BTreeMap<String, serde_json::Value> = BTreeMap::new();

    for entry in fs::read_dir(locales_dir).unwrap().flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        let lang = path.file_name().unwrap().to_str().unwrap().to_string();
        let json_path = path.join("translation.json");

        println!("cargo:rerun-if-changed={}", json_path.display());

        let content = fs::read_to_string(&json_path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&content).unwrap();

        if let Some(tray) = parsed.get("tray").cloned() {
            translations.insert(lang, tray);
        }
    }

    // English defines the schema
    let english = translations.get("en").unwrap().as_object().unwrap();
    let fields: Vec<_> = english
        .keys()
        .map(|k| (camel_to_snake(k), k.clone()))
        .collect();

    // Generate code
    let mut out = String::from(
        "// Auto-generated from src/i18n/locales/*/translation.json - do not edit\n\n",
    );

    // Struct
    out.push_str("#[derive(Debug, Clone)]\npub struct TrayStrings {\n");
    for (rust_field, _) in &fields {
        out.push_str(&format!("    pub {rust_field}: String,\n"));
    }
    out.push_str("}\n\n");

    // Static map
    out.push_str(
        "pub static TRANSLATIONS: Lazy<HashMap<&'static str, TrayStrings>> = Lazy::new(|| {\n",
    );
    out.push_str("    let mut m = HashMap::new();\n");

    for (lang, tray) in &translations {
        out.push_str(&format!("    m.insert(\"{lang}\", TrayStrings {{\n"));
        for (rust_field, json_key) in &fields {
            let val = tray.get(json_key).and_then(|v| v.as_str()).unwrap_or("");
            out.push_str(&format!(
                "        {rust_field}: \"{}\".to_string(),\n",
                escape_string(val)
            ));
        }
        out.push_str("    });\n");
    }

    out.push_str("    m\n});\n");

    fs::write(Path::new(&out_dir).join("tray_translations.rs"), out).unwrap();
}

fn camel_to_snake(s: &str) -> String {
    s.chars()
        .enumerate()
        .fold(String::new(), |mut acc, (i, c)| {
            if c.is_uppercase() && i > 0 {
                acc.push('_');
            }
            acc.push(c.to_lowercase().next().unwrap());
            acc
        })
}

fn escape_string(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}
