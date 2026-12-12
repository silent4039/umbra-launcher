//! A small read-only view of the Windows registry, so store scanners can be tested anywhere.

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Hive {
    LocalMachine,
    CurrentUser,
}

pub trait Registry: Sync {
    /// Names of the keys directly under `path`.
    fn subkeys(&self, hive: Hive, path: &str) -> Vec<String>;
    /// A string value. Missing keys, missing values and non-string values give `None`.
    fn value(&self, hive: Hive, path: &str, name: &str) -> Option<String>;
}

/// The real registry on Windows. Elsewhere it is always empty.
pub struct System;

#[cfg(windows)]
impl Registry for System {
    fn subkeys(&self, hive: Hive, path: &str) -> Vec<String> {
        open(hive, path).map_or_else(Vec::new, |key| key.enum_keys().flatten().collect())
    }

    fn value(&self, hive: Hive, path: &str, name: &str) -> Option<String> {
        let key = open(hive, path)?;
        if let Ok(text) = key.get_value::<String, _>(name) {
            return Some(text);
        }
        key.get_value::<u32, _>(name)
            .ok()
            .map(|number| number.to_string())
    }
}

#[cfg(windows)]
fn open(hive: Hive, path: &str) -> Option<winreg::RegKey> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
    let root = winreg::RegKey::predef(match hive {
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        Hive::CurrentUser => HKEY_CURRENT_USER,
    });
    root.open_subkey_with_flags(path, KEY_READ).ok()
}

#[cfg(not(windows))]
impl Registry for System {
    fn subkeys(&self, _hive: Hive, _path: &str) -> Vec<String> {
        Vec::new()
    }

    fn value(&self, _hive: Hive, _path: &str, _name: &str) -> Option<String> {
        None
    }
}

/// An in-memory registry for tests.
#[cfg(test)]
#[derive(Default)]
pub struct Fake {
    values: std::collections::BTreeMap<(Hive, String), Vec<(String, String)>>,
}

#[cfg(test)]
impl Fake {
    pub fn set(&mut self, hive: Hive, path: &str, name: &str, value: impl Into<String>) {
        self.values
            .entry((hive, path.to_lowercase()))
            .or_default()
            .push((name.to_lowercase(), value.into()));
    }
}

#[cfg(test)]
impl Registry for Fake {
    fn subkeys(&self, hive: Hive, path: &str) -> Vec<String> {
        let prefix = format!("{}\\", path.to_lowercase());
        let mut names: Vec<String> = self
            .values
            .keys()
            .filter(|(key_hive, key)| *key_hive == hive && key.starts_with(&prefix))
            .filter_map(|(_, key)| key[prefix.len()..].split('\\').next().map(str::to_owned))
            .collect();
        names.dedup();
        names
    }

    fn value(&self, hive: Hive, path: &str, name: &str) -> Option<String> {
        let name = name.to_lowercase();
        self.values
            .get(&(hive, path.to_lowercase()))?
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value.clone())
    }
}
