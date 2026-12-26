//! GNOME asks the person in the name of an app, and finds that name in the file called as the
//! identifier. The `.deb` brings one. An AppImage and a build of ours have none, so the app leaves it
//! in the folder of the person.

use std::path::{Path, PathBuf};
use std::{env, fs, io};

pub(super) fn ensure(identifier: &str, name: &str, program: &Path) {
    let file = Path::new("applications").join(format!("{identifier}.desktop"));
    let wanted = entry(name, program);
    let Some(own) = own_folder() else {
        return;
    };
    let own = own.join(&file);
    let is_kept = fs::read_to_string(&own).is_ok_and(|kept| kept == wanted);
    if is_kept || shared_folders().iter().any(|to| to.join(&file).exists()) {
        return;
    }
    if let Err(error) = write(&own, &wanted) {
        tracing::warn!(%error, "GNOME will not know the name of the app");
    }
}

fn write(file: &Path, text: &str) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(file, text)
}

fn own_folder() -> Option<PathBuf> {
    let set = env::var_os("XDG_DATA_HOME").filter(|path| !path.is_empty());
    set.map(PathBuf::from)
        .or_else(|| Some(Path::new(&env::var_os("HOME")?).join(".local/share")))
}

fn shared_folders() -> Vec<PathBuf> {
    let set = env::var_os("XDG_DATA_DIRS").filter(|paths| !paths.is_empty());
    let set = set.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    env::split_paths(&set).collect()
}

/// `NoDisplay`: the menu of apps does not get a second one.
fn entry(name: &str, program: &Path) -> String {
    let program = program.display().to_string();
    // The specification escapes once for the value and once for the quotes.
    let program: String = program
        .chars()
        .flat_map(|c| match c {
            '\\' => "\\\\\\\\".chars().collect(),
            '"' | '`' | '$' => vec!['\\', '\\', c],
            '%' => vec!['%', '%'],
            _ => vec![c],
        })
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{program}\"\nIcon=fazer-ai-audie\nNoDisplay=true\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_spaces_and_signs_still_runs() {
        let entry = entry("audie", Path::new("/home/ana/100% meu/$audie.AppImage"));
        assert!(
            entry.contains("\nExec=\"/home/ana/100%% meu/\\\\$audie.AppImage\"\n"),
            "{entry}"
        );
    }
}
