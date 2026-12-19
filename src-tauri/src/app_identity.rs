//! Which app this process is: the installed release (`ai.fazer.reader`) or
//! the dev app (`ai.fazer.reader.dev`, from `tauri.dev.conf.json`, which
//! `bun run tauri dev` merges in). The identifier comes from the merged
//! config, so `tauri dev --release` is still the dev app and
//! `tauri build --debug` is still the release. Everything that must keep the
//! two apart (keychain service, default shortcuts, update checks, the dev
//! marker) asks here, never `cfg!(debug_assertions)`.

use std::sync::OnceLock;

/// The identifier of a release build.
pub const RELEASE_IDENTIFIER: &str = "ai.fazer.reader";

/// The identifier `tauri.dev.conf.json` gives the dev app.
pub const DEV_IDENTIFIER: &str = "ai.fazer.reader.dev";

static IDENTIFIER: OnceLock<String> = OnceLock::new();

/// Records the identifier of the merged config, before anything reads it.
pub fn init(identifier: &str) {
    let _ = IDENTIFIER.set(identifier.to_string());
}

/// The app identifier. Before [`init`] (tests, the release smoke test) it is
/// the release one.
pub fn identifier() -> &'static str {
    IDENTIFIER
        .get()
        .map(String::as_str)
        .unwrap_or(RELEASE_IDENTIFIER)
}

/// Whether this is the dev app.
pub fn is_dev() -> bool {
    identifier() == DEV_IDENTIFIER
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_config_identifiers_are_these() {
        let release: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let dev: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.dev.conf.json")).unwrap();
        assert_eq!(release["identifier"], super::RELEASE_IDENTIFIER);
        assert_eq!(dev["identifier"], super::DEV_IDENTIFIER);
    }
}
