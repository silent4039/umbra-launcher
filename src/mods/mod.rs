//! Modding: find mods on Nexus Mods and Thunderstore, then install, switch on and off,
//! update and remove them without touching the game's own files for good.
//!
//! Every mod is unpacked into Umbra's own staging folder first. Switching a mod on copies
//! its files into the game folder; any game file it replaces is backed up and put back
//! when the mod is switched off or removed.

pub mod deploy;
pub mod http;
pub mod inbox;
pub mod nexus;
pub mod store;
pub mod thunderstore;
pub mod worker;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Nexus,
    Thunderstore,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::Nexus => "Nexus Mods",
            Self::Thunderstore => "Thunderstore",
        }
    }
}

/// A mod as a source lists it, ready to show in search results.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteMod {
    pub source: Source,
    /// Nexus mod id, or the Thunderstore `Namespace-Name`.
    pub id: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub version: String,
    pub downloads: u64,
    pub endorsements: u64,
    pub page_url: String,
    /// Direct download for Thunderstore packages. Nexus files are resolved at install time.
    pub download_url: Option<String>,
    /// Thunderstore dependency strings, `Namespace-Name-1.2.3`.
    pub dependencies: Vec<String>,
}

impl RemoteMod {
    pub fn key(&self) -> String {
        mod_key(self.source, &self.id)
    }
}

pub fn mod_key(source: Source, id: &str) -> String {
    match source {
        Source::Nexus => format!("nexus-{id}"),
        Source::Thunderstore => format!("ts-{id}"),
    }
}

/// True when `latest` is a newer version than `installed`. Falls back to a plain
/// comparison for version strings that are not semantic versions.
pub fn is_newer(installed: &str, latest: &str) -> bool {
    let parse = |value: &str| {
        let trimmed = value.trim().trim_start_matches(['v', 'V']);
        semver::Version::parse(trimmed)
            .or_else(|_| semver::Version::parse(&format!("{trimmed}.0")))
            .or_else(|_| semver::Version::parse(&format!("{trimmed}.0.0")))
            .ok()
    };
    match (parse(installed), parse(latest)) {
        (Some(installed), Some(latest)) => latest > installed,
        _ => !latest.trim().is_empty() && installed.trim() != latest.trim(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("1.0.0", "1.0.1"));
        assert!(is_newer("1.2", "1.10"));
        assert!(is_newer("v2", "v3"));
        assert!(!is_newer("1.10.0", "1.9.0"));
        assert!(!is_newer("1.0", "1.0.0"));
        assert!(is_newer("beta", "release"));
        assert!(!is_newer("same", "same"));
        assert!(!is_newer("1.0", ""));
    }
}
