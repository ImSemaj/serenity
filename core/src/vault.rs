//! Sign-ins go in the system's own password store: KWallet or GNOME Keyring on Linux, Credential Manager on Windows.
//! Without one they last until Serenity closes. They're never written anywhere else, because nothing else would encrypt them.
use crate::lock;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SERVICE: &str = "Serenity";

type Secrets = Mutex<HashMap<String, String>>;

pub enum Store {
    System,
    /// Tests bring their own, which outlasts closing Serenity like the real one does.
    Pretend(Arc<Secrets>),
    Missing,
}

pub struct Vault {
    store: Store,
    /// What the store didn't take.
    unstored: Secrets,
    /// Earlier alphas could leave sign-ins here, readable by anyone who got hold of the file.
    old_files: PathBuf,
}

impl Vault {
    pub fn new(store: Store, old_files: PathBuf) -> Self {
        Self { store, unstored: Secrets::default(), old_files }
    }

    fn old_file(&self, name: &str) -> PathBuf {
        self.old_files.join(format!("{name}.secret"))
    }

    pub fn get(&self, name: &str) -> Option<String> {
        // First, because the store can still hold an older one.
        lock(&self.unstored).get(name).cloned().or_else(|| match &self.store {
            // As bytes, because Windows only has room for 2,560 of them, and would store text at twice its size.
            Store::System => keyring::Entry::new(SERVICE, name).and_then(|entry| entry.get_secret()).ok().and_then(|secret| String::from_utf8(secret).ok()),
            Store::Pretend(secrets) => lock(secrets).get(name).cloned(),
            Store::Missing => None,
        })
    }

    /// Gives back whether it's still there after a restart.
    pub fn set(&self, name: &str, secret: &str) -> bool {
        let stored = match &self.store {
            Store::System => keyring::Entry::new(SERVICE, name).and_then(|entry| entry.set_secret(secret.as_bytes())).is_ok(),
            Store::Pretend(secrets) => {
                lock(secrets).insert(name.into(), secret.into());
                true
            }
            Store::Missing => false,
        };
        let mut unstored = lock(&self.unstored);
        if stored { unstored.remove(name) } else { unstored.insert(name.into(), secret.into()) };
        let _ = fs::remove_file(self.old_file(name));
        stored
    }

    /// Moves a sign-in from an earlier alpha's plain file to where it belongs. Gives back whether the store took it, or None when there was no file.
    pub fn adopt(&self, name: &str) -> Option<bool> {
        let old = fs::read_to_string(self.old_file(name)).ok().filter(|old| !old.is_empty())?;
        Some(self.set(name, &old))
    }

    pub fn forget(&self, name: &str) {
        match &self.store {
            Store::System => drop(keyring::Entry::new(SERVICE, name).and_then(|entry| entry.delete_credential())),
            Store::Pretend(secrets) => drop(lock(secrets).remove(name)),
            Store::Missing => {}
        }
        lock(&self.unstored).remove(name);
        let _ = fs::remove_file(self.old_file(name));
    }
}
