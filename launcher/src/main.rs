#![cfg_attr(windows, windows_subsystem = "windows")]
//! What the Start menu opens on Windows. Every version has a folder of its own, and this starts the newest.
//! So an update only has to add a folder, and never touches files that are in use.
use semver::Version;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let Ok(this) = std::env::current_exe() else { return };
    let (Some(folder), Some(name)) = (this.parent(), this.file_name()) else { return };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    for version in newest_first(folder) {
        let mut command = Command::new(version.join(name));
        command.args(&args);
        // Whoever asks it something waits for the answer.
        if args.is_empty() {
            if command.spawn().is_ok() {
                return;
            }
        } else if let Ok(status) = command.status() {
            std::process::exit(status.code().unwrap_or(1));
        }
    }
    std::process::exit(1);
}

fn newest_first(folder: &Path) -> Vec<PathBuf> {
    let mut all: Vec<(Version, PathBuf)> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter(|entry| entry.path().is_dir()).filter_map(|entry| Some((Version::parse(entry.file_name().to_str()?).ok()?, entry.path()))).collect();
    all.sort_by(|a, b| b.0.cmp(&a.0));
    all.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_with_the_newest_and_skips_other_folders() {
        let folder = std::env::temp_dir().join(format!("serenity-launcher-{}", std::process::id()));
        for name in ["2.0.0-alpha.9", "2.0.0-alpha.10", "2.0.0", "1.9.0", "qml"] {
            std::fs::create_dir_all(folder.join(name)).unwrap();
        }
        std::fs::write(folder.join("9.0.0"), "not a folder").unwrap();
        let names: Vec<_> = newest_first(&folder).iter().map(|path| path.file_name().unwrap().to_str().unwrap().to_string()).collect();
        assert_eq!(names, ["2.0.0", "2.0.0-alpha.10", "2.0.0-alpha.9", "1.9.0"]);
    }
}
