//! A small blocking HTTP layer shared by the mod sources. It only runs on background threads.

use serde::de::DeserializeOwned;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::time::Duration;

/// Identifies Umbra to the services it talks to, as Nexus Mods asks apps to do.
pub const APP_NAME: &str = "Umbra";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub type Result<T> = std::result::Result<T, String>;

pub fn agent() -> ureq::Agent {
    // ring is the TLS crypto provider: it builds anywhere without extra tools. Its
    // deprecation is only about post-quantum key exchange, which these sites don't need.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .user_agent(format!("{APP_NAME}/{APP_VERSION}"))
        .build()
        .into()
}

pub fn describe(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401) => "The service did not accept your API key.".into(),
        ureq::Error::StatusCode(403) => {
            "The service refused this request. Your account may not allow it.".into()
        }
        ureq::Error::StatusCode(404) => "Not found on the service.".into(),
        ureq::Error::StatusCode(429) => {
            "Too many requests for now. Wait a little and try again.".into()
        }
        ureq::Error::StatusCode(code) => format!("The service answered with error {code}."),
        ureq::Error::Io(error) => format!("Network error. {error}"),
        other => format!("Network error. {other}"),
    }
}

/// GETs `url` and decodes JSON, allowing bodies up to `limit` bytes.
pub fn get_json<T: DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    limit: u64,
) -> Result<T> {
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.call().map_err(describe)?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_json()
        .map_err(|error| format!("Could not read the reply. {error}"))
}

pub fn post_json<T: DeserializeOwned>(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    body: &serde_json::Value,
) -> Result<T> {
    let mut request = agent.post(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request.send_json(body).map_err(describe)?;
    response
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_json()
        .map_err(|error| format!("Could not read the reply. {error}"))
}

/// Streams `url` into `destination`, reporting `(received, total)` as it goes.
pub fn download(
    agent: &ureq::Agent,
    url: &str,
    destination: &Path,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<()> {
    let mut response = agent.get(url).call().map_err(describe)?;
    let total = response.body().content_length();
    let mut reader = response.body_mut().with_config().limit(u64::MAX).reader();
    let file = File::create(destination).map_err(|error| format!("Could not save. {error}"))?;
    let mut writer = BufWriter::new(file);
    let mut buffer = vec![0; 256 * 1024];
    let mut received = 0;
    progress(0, total);
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(format!("The download stopped. {error}")),
        };
        writer
            .write_all(&buffer[..read])
            .map_err(|error| format!("Could not save. {error}"))?;
        received += read as u64;
        progress(received, total);
    }
    writer
        .flush()
        .map_err(|error| format!("Could not save. {error}"))?;
    if total.is_some_and(|total| total != received) {
        return Err("The download ended early. Try again.".into());
    }
    Ok(())
}

/// Escapes a value for use in a URL query string.
pub fn encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Opens a web page in the default browser.
pub fn open_in_browser(url: &str) -> io::Result<()> {
    if !url.starts_with("https://") {
        return Err(io::Error::other("Only https links can be opened."));
    }
    #[cfg(windows)]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.args(["url.dll,FileProtocolHandler", url]);
        command
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(url);
        command
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(url);
        command
    };
    command.spawn().map(|_| ())
}
