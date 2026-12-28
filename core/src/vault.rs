//! Sign-ins go in the system's own password store: KWallet or GNOME Keyring on Linux, Credential Manager on Windows.
use std::fs;
use std::io::Write;
use std::path::PathBuf;

const SERVICE: &str = "Serenity";

pub struct Vault {
    folder: PathBuf,
    /// Tests, and anyone without a password store, use files only this account can read.
    files_only: bool,
}

impl Vault {
    pub fn new(folder: PathBuf, files_only: bool) -> Self {
        Self { folder, files_only }
    }

    fn entry(&self, name: &str) -> Option<keyring::Entry> {
        if self.files_only { None } else { keyring::Entry::new(SERVICE, name).ok() }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.secret"))
    }

    pub fn get(&self, name: &str) -> Option<String> {
        self.entry(name).and_then(|entry| entry.get_password().ok()).or_else(|| fs::read_to_string(self.file(name)).ok()).filter(|secret| !secret.is_empty())
    }

    /// Gives back whether the system's store has it. False means it's in a private file instead.
    pub fn set(&self, name: &str, secret: &str) -> std::io::Result<bool> {
        if self.entry(name).is_some_and(|entry| entry.set_password(secret).is_ok()) {
            let _ = fs::remove_file(self.file(name));
            return Ok(true);
        }
        fs::create_dir_all(&self.folder)?;
        let mut file = crate::files::private(&self.file(name))?;
        file.write_all(secret.as_bytes())?;
        file.sync_all()?;
        Ok(false)
    }

    pub fn forget(&self, name: &str) {
        if let Some(entry) = self.entry(name) {
            let _ = entry.delete_credential();
        }
        let _ = fs::remove_file(self.file(name));
    }
}
