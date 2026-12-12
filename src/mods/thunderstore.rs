//! Thunderstore, the open mod site for games like Lethal Company, Valheim and Risk of Rain 2.
//! It needs no account. Packages list their dependencies, which Umbra installs too.

use super::http::{self, Result};
use super::{RemoteMod, Source};
use crate::library::{read_json, write_json};
use serde::de::{self, Deserializer, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::io::BufReader;
use std::path::Path;
use std::time::{Duration, SystemTime};

const SITE: &str = "https://thunderstore.io";
/// How long a downloaded community listing is reused before fetching it again.
const LISTING_MAX_AGE: Duration = Duration::from_secs(6 * 60 * 60);

/// One package from a community listing, slimmed down to what Umbra shows and installs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Package {
    pub full_name: String,
    pub owner: String,
    pub name: String,
    #[serde(default)]
    pub package_url: String,
    #[serde(default)]
    pub rating_score: u64,
    #[serde(default)]
    pub is_deprecated: bool,
    #[serde(default)]
    pub has_nsfw_content: bool,
    /// The newest version only, plus the downloads of every version added up.
    #[serde(alias = "versions", deserialize_with = "latest_version")]
    pub latest: Version,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Version {
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub download_url: String,
    #[serde(default)]
    pub downloads: u64,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

/// Reads either a saved `Version` or the listing's `versions` array (newest first),
/// keeping only the newest entry so huge listings stay small in memory.
fn latest_version<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Version, D::Error> {
    struct Latest;
    impl<'de> Visitor<'de> for Latest {
        type Value = Version;
        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a version or a list of versions")
        }
        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut seq: A,
        ) -> std::result::Result<Version, A::Error> {
            let mut latest: Option<Version> = None;
            let mut downloads = 0;
            while let Some(version) = seq.next_element::<Version>()? {
                downloads += version.downloads;
                latest.get_or_insert(version);
            }
            let mut latest = latest.ok_or_else(|| de::Error::custom("package has no versions"))?;
            latest.downloads = downloads;
            Ok(latest)
        }
        fn visit_map<A: de::MapAccess<'de>>(
            self,
            map: A,
        ) -> std::result::Result<Version, A::Error> {
            Version::deserialize(de::value::MapAccessDeserializer::new(map))
        }
    }
    deserializer.deserialize_any(Latest)
}

impl Package {
    pub fn to_remote(&self) -> RemoteMod {
        RemoteMod {
            source: Source::Thunderstore,
            id: self.full_name.clone(),
            name: self.name.replace('_', " "),
            author: self.owner.clone(),
            summary: self.latest.description.clone(),
            version: self.latest.version_number.clone(),
            downloads: self.latest.downloads,
            endorsements: self.rating_score,
            page_url: self.package_url.clone(),
            download_url: Some(self.latest.download_url.clone()),
            dependencies: self.latest.dependencies.clone(),
        }
    }
}

/// Splits `Namespace-Name-1.2.3` into (`Namespace-Name`, `1.2.3`).
pub fn split_dependency(dependency: &str) -> Option<(String, String)> {
    let mut parts = dependency.splitn(3, '-');
    let (namespace, name, version) = (parts.next()?, parts.next()?, parts.next()?);
    let valid = |part: &str| {
        !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    (valid(namespace) && valid(name) && !version.is_empty())
        .then(|| (format!("{namespace}-{name}"), version.to_owned()))
}

pub fn valid_community(community: &str) -> bool {
    !community.is_empty()
        && community
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Guesses a community slug from a game title: "Lethal Company" becomes "lethal-company".
pub fn guess_community(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

pub struct Thunderstore {
    agent: ureq::Agent,
}

impl Thunderstore {
    pub fn new(agent: ureq::Agent) -> Self {
        Self { agent }
    }

    /// Every package in a community, from a cache file when it is recent enough.
    pub fn listing(
        &self,
        community: &str,
        cache_dir: &Path,
        refresh: bool,
    ) -> Result<Vec<Package>> {
        if !valid_community(community) {
            return Err(
                "Set this game's Thunderstore community first, like lethal-company.".into(),
            );
        }
        let cache = cache_dir.join(format!("thunderstore-{community}.json"));
        let fresh = std::fs::metadata(&cache)
            .and_then(|meta| meta.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age < LISTING_MAX_AGE);
        if fresh
            && !refresh
            && let Ok(packages) = read_json::<Vec<Package>>(&cache)
            && !packages.is_empty()
        {
            return Ok(packages);
        }
        let url = format!("{SITE}/c/{community}/api/v1/package/");
        let mut response = self
            .agent
            .get(&url)
            .header("Accept", "application/json")
            .call()
            .map_err(|error| match error {
                ureq::Error::StatusCode(404) => {
                    format!("Thunderstore has no community called {community}.")
                }
                other => http::describe(other),
            })?;
        let reader = response.body_mut().with_config().limit(u64::MAX).reader();
        let packages: Vec<Package> = serde_json::from_reader(BufReader::new(reader))
            .map_err(|error| format!("Could not read the Thunderstore listing. {error}"))?;
        let _ = std::fs::create_dir_all(cache_dir).and_then(|()| write_json(&cache, &packages));
        Ok(packages)
    }

    pub fn search(&self, community: &str, cache_dir: &Path, query: &str) -> Result<Vec<RemoteMod>> {
        let packages = self.listing(community, cache_dir, false)?;
        Ok(search_packages(&packages, query))
    }

    /// The newest version of one package, straight from Thunderstore.
    pub fn package(&self, full_name: &str) -> Result<RemoteMod> {
        let (namespace, name) = full_name
            .split_once('-')
            .ok_or("That is not a Thunderstore package name.")?;
        #[derive(Deserialize)]
        struct Experimental {
            full_name: String,
            owner: String,
            name: String,
            #[serde(default)]
            package_url: String,
            #[serde(default)]
            rating_score: i64,
            #[serde(default)]
            total_downloads: i64,
            latest: Version,
        }
        let url = format!(
            "{SITE}/api/experimental/package/{}/{}/",
            http::encode(namespace),
            http::encode(name)
        );
        let found: Experimental = http::get_json(
            &self.agent,
            &url,
            &[("Accept", "application/json")],
            8 << 20,
        )?;
        let mut package = Package {
            full_name: found.full_name,
            owner: found.owner,
            name: found.name,
            package_url: found.package_url,
            rating_score: found.rating_score.max(0) as u64,
            is_deprecated: false,
            has_nsfw_content: false,
            latest: found.latest,
        };
        package.latest.downloads = found.total_downloads.max(0) as u64;
        Ok(package.to_remote())
    }
}

/// Matches packages by name or author, best matches and most downloaded first. With no
/// query, lists the most downloaded packages.
pub fn search_packages(packages: &[Package], query: &str) -> Vec<RemoteMod> {
    let needle = query.trim().to_lowercase().replace(' ', "_");
    let mut matches: Vec<(u8, &Package)> = packages
        .iter()
        .filter(|package| !package.is_deprecated && !package.has_nsfw_content)
        .filter_map(|package| {
            if needle.is_empty() {
                return Some((1, package));
            }
            let name = package.name.to_lowercase();
            if name == needle {
                Some((3, package))
            } else if name.contains(&needle) {
                Some((2, package))
            } else if package.owner.to_lowercase().contains(&needle)
                || package
                    .latest
                    .description
                    .to_lowercase()
                    .contains(&needle.replace('_', " "))
            {
                Some((1, package))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then(b.1.latest.downloads.cmp(&a.1.latest.downloads))
    });
    matches
        .into_iter()
        .take(60)
        .map(|(_, package)| package.to_remote())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LISTING: &str = r#"[
        {"name": "BepInExPack", "full_name": "BepInEx-BepInExPack", "owner": "BepInEx",
         "package_url": "https://thunderstore.io/c/lethal-company/p/BepInEx/BepInExPack/",
         "rating_score": 900, "is_pinned": true, "is_deprecated": false, "has_nsfw_content": false,
         "categories": ["Libraries"], "uuid4": "x",
         "versions": [
            {"name": "BepInExPack", "version_number": "5.4.2100", "description": "The loader",
             "download_url": "https://thunderstore.io/package/download/BepInEx/BepInExPack/5.4.2100/",
             "downloads": 100, "dependencies": [], "icon": "x", "file_size": 1},
            {"version_number": "5.4.2000", "downloads": 50, "dependencies": []}
         ]},
        {"name": "More_Suits", "full_name": "x753-More_Suits", "owner": "x753",
         "rating_score": 10, "is_deprecated": false, "has_nsfw_content": false,
         "versions": [{"version_number": "1.4.1", "description": "Adds suits", "downloads": 70,
            "download_url": "https://thunderstore.io/package/download/x753/More_Suits/1.4.1/",
            "dependencies": ["BepInEx-BepInExPack-5.4.2100"]}]},
        {"name": "Old", "full_name": "a-Old", "owner": "a", "is_deprecated": true,
         "versions": [{"version_number": "1.0.0"}]}
    ]"#;

    #[test]
    fn keeps_only_the_latest_version() {
        let packages: Vec<Package> = serde_json::from_str(LISTING).unwrap();
        assert_eq!(packages[0].latest.version_number, "5.4.2100");
        assert_eq!(packages[0].latest.downloads, 150);
        // The slim form saved to the cache reads back the same.
        let saved = serde_json::to_string(&packages).unwrap();
        let reread: Vec<Package> = serde_json::from_str(&saved).unwrap();
        assert_eq!(reread, packages);
    }

    #[test]
    fn searches_packages() {
        let packages: Vec<Package> = serde_json::from_str(LISTING).unwrap();
        let found = search_packages(&packages, "more suits");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name, "More Suits");
        assert_eq!(found[0].key(), "ts-x753-More_Suits");
        assert_eq!(found[0].dependencies, ["BepInEx-BepInExPack-5.4.2100"]);
        let all = search_packages(&packages, "");
        assert_eq!(all.len(), 2, "deprecated packages are hidden");
        assert_eq!(all[0].id, "BepInEx-BepInExPack");
    }

    #[test]
    fn reads_dependencies_and_communities() {
        assert_eq!(
            split_dependency("BepInEx-BepInExPack-5.4.2100"),
            Some(("BepInEx-BepInExPack".into(), "5.4.2100".into()))
        );
        assert_eq!(split_dependency("bad"), None);
        assert_eq!(split_dependency("../x-y-1"), None);
        assert_eq!(guess_community("Lethal Company"), "lethal-company");
        assert_eq!(guess_community("Risk of Rain 2"), "risk-of-rain-2");
        assert!(valid_community("lethal-company"));
        assert!(!valid_community("../api"));
    }
}
