//! Nexus Mods. Uses the person's own API key, which they copy from their Nexus account.
//!
//! Direct downloads through the API are a Nexus Premium feature. Free accounts download by
//! pressing "Mod manager download" on the mod's page, which opens an `nxm://` link that
//! Umbra receives and installs; that link carries a one-time key for the download.

use super::http::{self, APP_NAME, APP_VERSION, Result};
use super::{RemoteMod, Source};
use serde::Deserialize;

const API: &str = "https://api.nexusmods.com";
const SITE: &str = "https://www.nexusmods.com";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub name: String,
    #[serde(default)]
    pub is_premium: bool,
}

#[derive(Debug, Deserialize)]
struct ModInfo {
    mod_id: u64,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    endorsement_count: Option<u64>,
    #[serde(default)]
    mod_downloads: Option<u64>,
    #[serde(default = "yes")]
    available: bool,
    #[serde(default)]
    contains_adult_content: bool,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ModFile {
    pub file_id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub category_name: Option<String>,
    #[serde(default)]
    pub is_primary: bool,
    #[serde(default)]
    pub uploaded_timestamp: u64,
}

#[derive(Deserialize)]
struct FileList {
    files: Vec<ModFile>,
}

#[derive(Deserialize)]
struct DownloadLink {
    #[serde(rename = "URI")]
    uri: String,
}

/// A parsed `nxm://domain/mods/<mod>/files/<file>?key=..&expires=..` link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NxmLink {
    pub domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub key: Option<String>,
    pub expires: Option<String>,
}

impl NxmLink {
    pub fn parse(link: &str) -> Option<Self> {
        let rest = link.trim().strip_prefix("nxm://")?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
        let [domain, "mods", mod_id, "files", file_id] = parts.as_slice() else {
            return None;
        };
        let valid = |value: &str| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        };
        if !valid(domain) {
            return None;
        }
        let mut link = Self {
            domain: domain.to_lowercase(),
            mod_id: mod_id.parse().ok()?,
            file_id: file_id.parse().ok()?,
            key: None,
            expires: None,
        };
        for pair in query.split('&') {
            match pair.split_once('=') {
                Some(("key", value)) if valid(value) => link.key = Some(value.into()),
                Some(("expires", value)) if valid(value) => link.expires = Some(value.into()),
                _ => {}
            }
        }
        Some(link)
    }
}

pub fn mod_page(domain: &str, mod_id: &str) -> String {
    format!("{SITE}/{domain}/mods/{mod_id}")
}

pub fn files_page(domain: &str, mod_id: &str) -> String {
    format!("{SITE}/{domain}/mods/{mod_id}?tab=files")
}

pub const API_KEY_PAGE: &str = "https://www.nexusmods.com/users/myaccount?tab=api";

/// Keeps game domains to the characters Nexus uses, so they are safe inside URLs.
pub fn valid_domain(domain: &str) -> bool {
    !domain.is_empty()
        && domain
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub struct Nexus {
    agent: ureq::Agent,
    key: String,
}

impl Nexus {
    pub fn new(agent: ureq::Agent, key: &str) -> Result<Self> {
        let key = key.trim();
        if key.is_empty() {
            return Err("Add your Nexus Mods API key in Settings first.".into());
        }
        Ok(Self {
            agent,
            key: key.into(),
        })
    }

    fn headers(&self) -> [(&str, &str); 4] {
        [
            ("apikey", self.key.as_str()),
            ("Application-Name", APP_NAME),
            ("Application-Version", APP_VERSION),
            ("Accept", "application/json"),
        ]
    }

    fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T> {
        http::get_json(
            &self.agent,
            &format!("{API}{path}"),
            &self.headers(),
            32 << 20,
        )
    }

    pub fn validate(&self) -> Result<Account> {
        self.get("/v1/users/validate.json")
    }

    /// Searches a game's mods by name. Without a search term, lists trending mods.
    pub fn search(&self, domain: &str, query: &str) -> Result<Vec<RemoteMod>> {
        if !valid_domain(domain) {
            return Err("Set this game's Nexus Mods name first, like skyrimspecialedition.".into());
        }
        let query = query.trim();
        if query.is_empty() {
            let list: Vec<ModInfo> = self.get(&format!("/v1/games/{domain}/mods/trending.json"))?;
            return Ok(to_remote(domain, list));
        }
        match self.search_graphql(domain, query) {
            Ok(found) => Ok(found),
            // The search API is newer than the feeds; fall back to filtering the feeds.
            Err(_) => {
                let needle = query.to_lowercase();
                let mut found = Vec::new();
                for feed in ["trending", "latest_updated", "latest_added"] {
                    let list: Vec<ModInfo> =
                        self.get(&format!("/v1/games/{domain}/mods/{feed}.json"))?;
                    for item in to_remote(domain, list) {
                        if item.name.to_lowercase().contains(&needle)
                            && !found.iter().any(|known: &RemoteMod| known.id == item.id)
                        {
                            found.push(item);
                        }
                    }
                }
                Ok(found)
            }
        }
    }

    fn search_graphql(&self, domain: &str, query: &str) -> Result<Vec<RemoteMod>> {
        const SEARCH: &str = "query Search($game: String!, $term: String!) {
  mods(
    filter: { gameDomainName: { value: $game, op: EQUALS }, name: { value: $term, op: WILDCARD } }
    sort: { endorsements: { direction: DESC } }
    count: 40
  ) { nodes { modId name summary version author endorsements downloads adultContent } }
}";
        let body = serde_json::json!({
            "query": SEARCH,
            "variables": { "game": domain, "term": format!("*{query}*") },
        });
        let reply: serde_json::Value = http::post_json(
            &self.agent,
            &format!("{API}/v2/graphql"),
            &self.headers(),
            &body,
        )?;
        parse_graphql(domain, &reply)
    }

    pub fn mod_info(&self, domain: &str, mod_id: &str) -> Result<RemoteMod> {
        let info: ModInfo = self.get(&format!("/v1/games/{domain}/mods/{mod_id}.json"))?;
        let mut list = to_remote_all(domain, vec![info]);
        list.pop().ok_or_else(|| "Mod not found.".into())
    }

    pub fn files(&self, domain: &str, mod_id: &str) -> Result<Vec<ModFile>> {
        let list: FileList = self.get(&format!("/v1/games/{domain}/mods/{mod_id}/files.json"))?;
        Ok(list.files)
    }

    /// A download URL for one file. `key`/`expires` come from an nxm link; without them the
    /// account needs Nexus Premium.
    pub fn download_url(
        &self,
        domain: &str,
        mod_id: u64,
        file_id: u64,
        link: Option<&NxmLink>,
    ) -> Result<String> {
        let mut path =
            format!("/v1/games/{domain}/mods/{mod_id}/files/{file_id}/download_link.json");
        if let Some(NxmLink {
            key: Some(key),
            expires: Some(expires),
            ..
        }) = link
        {
            path.push_str(&format!(
                "?key={}&expires={}",
                http::encode(key),
                http::encode(expires)
            ));
        }
        let links: Vec<DownloadLink> = self.get(&path).map_err(|error| {
            if link.is_none() && error.contains("refused") {
                "Direct downloads need Nexus Premium. Use Mod manager download on the mod's page instead.".into()
            } else {
                error
            }
        })?;
        links
            .into_iter()
            .map(|link| link.uri)
            .find(|uri| uri.starts_with("https://"))
            .ok_or_else(|| "Nexus did not offer a download for this file.".into())
    }
}

/// The file a one-click install should use: the primary main file, else the newest main file.
pub fn pick_main_file(files: &[ModFile]) -> Option<&ModFile> {
    let category = |file: &ModFile| file.category_name.as_deref().unwrap_or("").to_uppercase();
    files
        .iter()
        .find(|file| file.is_primary && category(file) == "MAIN")
        .or_else(|| {
            files
                .iter()
                .filter(|file| category(file) == "MAIN")
                .max_by_key(|file| file.uploaded_timestamp)
        })
        .or_else(|| {
            files
                .iter()
                .filter(|file| {
                    !matches!(
                        category(file).as_str(),
                        "OLD_VERSION" | "ARCHIVED" | "DELETED"
                    )
                })
                .max_by_key(|file| file.uploaded_timestamp)
        })
}

fn to_remote(domain: &str, list: Vec<ModInfo>) -> Vec<RemoteMod> {
    to_remote_all(
        domain,
        list.into_iter()
            .filter(|info| info.available && !info.contains_adult_content && info.name.is_some())
            .collect(),
    )
}

fn to_remote_all(domain: &str, list: Vec<ModInfo>) -> Vec<RemoteMod> {
    list.into_iter()
        .map(|info| {
            let id = info.mod_id.to_string();
            RemoteMod {
                source: Source::Nexus,
                name: info.name.unwrap_or_else(|| format!("Mod {id}")),
                author: info.author.unwrap_or_default(),
                summary: clean_summary(&info.summary.unwrap_or_default()),
                version: info.version.unwrap_or_default(),
                downloads: info.mod_downloads.unwrap_or_default(),
                endorsements: info.endorsement_count.unwrap_or_default(),
                page_url: mod_page(domain, &id),
                download_url: None,
                dependencies: Vec::new(),
                id,
            }
        })
        .collect()
}

fn parse_graphql(domain: &str, reply: &serde_json::Value) -> Result<Vec<RemoteMod>> {
    if reply.get("errors").is_some_and(|errors| !errors.is_null()) {
        return Err("Nexus search is unavailable right now.".into());
    }
    let nodes = reply
        .pointer("/data/mods/nodes")
        .and_then(|nodes| nodes.as_array())
        .ok_or("Nexus search replied in an unexpected way.")?;
    let number = |node: &serde_json::Value, key: &str| node.get(key).and_then(|v| v.as_u64());
    let string = |node: &serde_json::Value, key: &str| {
        node.get(key).and_then(|v| v.as_str()).map(str::to_owned)
    };
    Ok(nodes
        .iter()
        .filter(|node| {
            !node
                .get("adultContent")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
        })
        .filter_map(|node| {
            Some(ModInfo {
                mod_id: number(node, "modId")?,
                name: string(node, "name"),
                summary: string(node, "summary"),
                version: string(node, "version"),
                author: string(node, "author"),
                endorsement_count: number(node, "endorsements"),
                mod_downloads: number(node, "downloads"),
                available: true,
                contains_adult_content: false,
            })
        })
        .collect::<Vec<_>>())
    .map(|list| to_remote(domain, list))
}

/// Nexus summaries can hold BBCode and HTML line breaks; keep plain text.
fn clean_summary(summary: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in summary.replace("<br />", " ").replace("<br/>", " ").chars() {
        match c {
            '[' | '<' => in_tag = true,
            ']' | '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(if c.is_whitespace() { ' ' } else { c }),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nxm_links() {
        let link = NxmLink::parse(
            "nxm://skyrimspecialedition/mods/266/files/1000?key=AbC_1&expires=1700000000&user_id=5",
        )
        .unwrap();
        assert_eq!(link.domain, "skyrimspecialedition");
        assert_eq!((link.mod_id, link.file_id), (266, 1000));
        assert_eq!(link.key.as_deref(), Some("AbC_1"));
        assert_eq!(link.expires.as_deref(), Some("1700000000"));
        assert!(
            NxmLink::parse("nxm://game/mods/1/files/2")
                .unwrap()
                .key
                .is_none()
        );
        assert!(NxmLink::parse("nxm://game/collections/abc").is_none());
        assert!(NxmLink::parse("nxm://ga.me/mods/1/files/2").is_none());
        assert!(NxmLink::parse("https://game/mods/1/files/2").is_none());
    }

    #[test]
    fn reads_mod_feeds() {
        let list: Vec<ModInfo> = serde_json::from_str(
            r#"[
                {"mod_id": 3, "name": "Better Lights", "summary": "Brighter [b]nights[/b]<br />and more",
                 "version": "1.2", "author": "Lux", "endorsement_count": 10, "mod_downloads": 900,
                 "available": true, "contains_adult_content": false, "status": "published"},
                {"mod_id": 4, "name": null, "available": false},
                {"mod_id": 5, "name": "Hidden", "contains_adult_content": true}
            ]"#,
        )
        .unwrap();
        let mods = to_remote("cyberpunk2077", list);
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].id, "3");
        assert_eq!(mods[0].summary, "Brighter nights and more");
        assert_eq!(
            mods[0].page_url,
            "https://www.nexusmods.com/cyberpunk2077/mods/3"
        );
        assert_eq!(mods[0].key(), "nexus-3");
    }

    #[test]
    fn reads_graphql_search() {
        let reply = serde_json::json!({"data": {"mods": {"nodes": [
            {"modId": 7, "name": "Map", "summary": "A map", "version": "2.0", "author": "Cart",
             "endorsements": 5, "downloads": 50, "adultContent": false},
            {"modId": 8, "name": "Nope", "adultContent": true}
        ]}}});
        let mods = parse_graphql("eldenring", &reply).unwrap();
        assert_eq!(mods.len(), 1);
        assert_eq!((mods[0].name.as_str(), mods[0].downloads), ("Map", 50));
        assert!(parse_graphql("eldenring", &serde_json::json!({"errors": [{}]})).is_err());
    }

    #[test]
    fn picks_the_main_file() {
        let files: FileList = serde_json::from_str(
            r#"{"files": [
                {"file_id": 1, "name": "Old", "category_name": "OLD_VERSION", "uploaded_timestamp": 1},
                {"file_id": 2, "name": "Main", "category_name": "MAIN", "uploaded_timestamp": 2},
                {"file_id": 3, "name": "Main new", "category_name": "MAIN", "uploaded_timestamp": 3},
                {"file_id": 4, "name": "Optional", "category_name": "OPTIONAL", "uploaded_timestamp": 9}
            ]}"#,
        )
        .unwrap();
        assert_eq!(pick_main_file(&files.files).unwrap().file_id, 3);
        let mut primary = files.files.clone();
        primary[1].is_primary = true;
        assert_eq!(pick_main_file(&primary).unwrap().file_id, 2);
        assert_eq!(pick_main_file(&files.files[3..]).unwrap().file_id, 4);
        assert!(pick_main_file(&files.files[..1]).is_none());
    }

    #[test]
    fn checks_domains() {
        assert!(valid_domain("skyrimspecialedition"));
        assert!(valid_domain("baldursgate3"));
        assert!(!valid_domain("../users"));
        assert!(!valid_domain(""));
    }
}
