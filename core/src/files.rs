//! Keeping things on disk. A file that can't be read is never treated as a first launch.
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

pub struct Kept<T> {
    path: PathBuf,
    pub data: T,
    /// The file exists but the system won't let us read it. Writing would replace something we've never seen.
    locked: bool,
}

impl<T: Serialize + DeserializeOwned + Default> Kept<T> {
    /// Opens the file, or its backup when it's damaged. The message says what happened, when something did.
    pub fn open(path: PathBuf) -> (Self, Option<String>) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        match read::<T>(&path) {
            Ok(data) => (Self { path, data, locked: false }, None),
            Err(Trouble::Missing) => match read::<T>(&backup(&path)) {
                // The main file went missing between two steps of a save.
                Ok(data) => (Self { path, data, locked: false }, None),
                Err(_) => (Self { path, data: T::default(), locked: false }, None),
            },
            Err(Trouble::Unreadable(error)) => {
                let message = format!("Serenity can’t read its {name} file ({error}), so changes to it won’t be saved. The file wasn’t touched.");
                (Self { path, data: T::default(), locked: true }, Some(message))
            }
            Err(Trouble::Malformed) => {
                let kept = path.with_extension(format!("damaged-{}.json", crate::now_ms()));
                if fs::copy(&path, &kept).is_err() {
                    let message = format!("Serenity’s {name} file is damaged and couldn’t be copied, so it wasn’t touched and changes won’t be saved.");
                    return (Self { path, data: T::default(), locked: true }, Some(message));
                }
                let (data, outcome) = match read::<T>(&backup(&path)) {
                    Ok(data) => (data, "Serenity went back to the last good copy"),
                    Err(_) => (T::default(), "there was no good copy, so it started fresh"),
                };
                let message = format!("Serenity’s {name} file was damaged. {}. The damaged file is kept as {}.", capital(outcome), kept.file_name().unwrap_or_default().to_string_lossy());
                (Self { path, data, locked: false }, Some(message))
            }
        }
    }

    /// Resolves only once it's really on disk.
    pub fn save(&self) -> io::Result<()> {
        if self.locked {
            return Err(io::Error::new(ErrorKind::PermissionDenied, "the file couldn’t be read"));
        }
        let folder = self.path.parent().unwrap_or(Path::new("."));
        fs::create_dir_all(folder)?;
        let new = self.path.with_extension("new");
        let mut file = private(&new)?;
        file.write_all(&serde_json::to_vec_pretty(&self.data)?)?;
        // Without this, a power cut can leave an empty file behind the new name.
        file.sync_all()?;
        drop(file);
        if self.path.exists() && read::<T>(&self.path).is_ok() {
            fs::rename(&self.path, backup(&self.path))?;
        }
        fs::rename(&new, &self.path)?;
        #[cfg(unix)]
        File::open(folder)?.sync_all()?;
        Ok(())
    }
}

enum Trouble {
    Missing,
    Unreadable(ErrorKind),
    Malformed,
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<T, Trouble> {
    let text = fs::read(path).map_err(|error| if error.kind() == ErrorKind::NotFound { Trouble::Missing } else { Trouble::Unreadable(error.kind()) })?;
    serde_json::from_slice(&text).map_err(|_| Trouble::Malformed)
}

fn backup(path: &Path) -> PathBuf {
    path.with_extension("backup.json")
}

/// Only this account on the PC can read it.
pub fn private(path: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// Says that a folder is in use, for as long as this is kept. The system takes it back by itself, even after a crash.
pub struct Claim(#[allow(dead_code)] Option<File>);

/// None when another copy of Serenity has it. A disk that can't tell doesn't keep anyone out.
pub fn claim(folder: &Path) -> Option<Claim> {
    let _ = fs::create_dir_all(folder);
    let Ok(file) = File::options().write(true).create(true).truncate(false).open(folder.join("open.lock")) else { return Some(Claim(None)) };
    match file.try_lock() {
        Err(TryLockError::WouldBlock) => None,
        _ => Some(Claim(Some(file))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    type Data = BTreeMap<String, i32>;

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("serenity-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder.join("settings.json")
    }
    fn write(path: &Path, value: i32) {
        let (mut kept, _) = Kept::<Data>::open(path.into());
        kept.data.insert("a".into(), value);
        kept.save().unwrap();
    }

    #[test]
    fn a_first_launch_is_quiet() {
        let (kept, message) = Kept::<Data>::open(place("first"));
        assert!(kept.data.is_empty() && message.is_none());
    }
    #[test]
    fn a_damaged_file_is_kept_and_the_backup_comes_back() {
        let path = place("damaged");
        write(&path, 1);
        write(&path, 2);
        fs::write(&path, r#"{"a": 2"#).unwrap();
        let (kept, message) = Kept::<Data>::open(path.clone());
        assert_eq!(kept.data["a"], 1);
        assert!(message.unwrap().contains("last good copy"));
        let saved: Vec<_> = fs::read_dir(path.parent().unwrap()).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().contains("damaged")).collect();
        assert_eq!(fs::read_to_string(saved[0].path()).unwrap(), r#"{"a": 2"#);
        // Saving again must not put the damaged one over the good backup.
        kept.save().unwrap();
        assert_eq!(Kept::<Data>::open(path).0.data["a"], 1);
    }
    #[test]
    fn a_power_cut_that_leaves_an_empty_file_is_damage_too() {
        let path = place("empty");
        write(&path, 1);
        write(&path, 2);
        fs::write(&path, "").unwrap();
        assert_eq!(Kept::<Data>::open(path).0.data["a"], 1);
    }
    #[test]
    fn a_file_we_cannot_read_is_never_replaced() {
        let path = place("locked");
        fs::create_dir(&path).unwrap(); // Reading a folder fails without it being missing.
        let (mut kept, message) = Kept::<Data>::open(path.clone());
        assert!(message.unwrap().contains("can’t read"));
        kept.data.insert("a".into(), 1);
        assert!(kept.save().is_err() && path.is_dir());
    }
    #[test]
    fn a_save_cut_short_leaves_the_old_file() {
        let path = place("short");
        write(&path, 1);
        fs::write(path.with_extension("new"), "{\"a\":").unwrap();
        assert_eq!(Kept::<Data>::open(path).0.data["a"], 1);
    }

    #[test]
    fn only_one_copy_has_a_folder_at_a_time() {
        let folder = std::env::temp_dir().join(format!("serenity-claim-{}", std::process::id()));
        let first = claim(&folder).unwrap();
        assert!(claim(&folder).is_none());
        assert!(claim(&folder.join("another")).is_some());
        drop(first);
        assert!(claim(&folder).is_some());
    }
}
