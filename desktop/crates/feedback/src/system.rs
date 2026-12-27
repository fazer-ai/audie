use std::fmt;

use os_info::Info;
use serde::Serialize;

/// The computer, as far as a problem report needs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct System {
    /// `macos`, `windows` or `linux`.
    pub name: &'static str,
    pub version: String,
    pub arch: &'static str,
}

impl System {
    /// On Linux and Windows it runs a program or reads the registry, so not on the main thread.
    #[must_use]
    pub fn current() -> Self {
        let info = os_info::get();
        Self {
            name: std::env::consts::OS,
            version: version(std::env::consts::OS, &info),
            arch: std::env::consts::ARCH,
        }
    }
}

impl fmt::Display for System {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self.name {
            "macos" => "macOS",
            "windows" => "Windows",
            "linux" => "Linux",
            other => other,
        };
        write!(f, "{name} {} ({})", self.version, self.arch)
    }
}

/// "27.3", "11 Pro 10.0.26200", "Ubuntu 24.04".
fn version(os: &str, info: &Info) -> String {
    let number = info.version().to_string();
    let version = match os {
        "windows" => {
            let edition = info.edition().unwrap_or_default();
            format!("{} {number}", edition.trim_start_matches("Windows").trim())
        }
        "linux" => format!("{} {number}", info.os_type()),
        _ => number,
    };
    // As much as the hub takes.
    version.trim().chars().take(60).collect()
}

#[cfg(test)]
mod tests {
    use super::{System, version};

    #[test]
    fn each_system_says_its_version_its_own_way() {
        let info = os_info::Info::with_type(os_info::Type::Ubuntu);
        assert_eq!(version("linux", &info), "Ubuntu Unknown");
        assert_eq!(version("windows", &info), "Unknown");
        assert_eq!(version("macos", &info), "Unknown");
    }

    #[test]
    fn this_computer_says_what_the_hub_takes() {
        let system = System::current();
        assert!(["macos", "windows", "linux"].contains(&system.name));
        assert!(!system.version.is_empty() && system.version.chars().count() <= 60);
        assert!(system.arch.len() <= 20);
    }
}
