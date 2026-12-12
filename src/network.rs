//! Network tools: live latency to game regions, DNS speed tests and presets, and
//! a one-click free VPN (Cloudflare WARP) or a WireGuard tunnel the player already has.

use crate::boost::{self, Outcome, quote};
use std::collections::VecDeque;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Cloud data centres where most online game servers are hosted.
pub const REGIONS: [(&str, &str); 8] = [
    ("UK · London", "dynamodb.eu-west-2.amazonaws.com"),
    ("Europe · Frankfurt", "dynamodb.eu-central-1.amazonaws.com"),
    ("US East · Virginia", "dynamodb.us-east-1.amazonaws.com"),
    ("US West · California", "dynamodb.us-west-1.amazonaws.com"),
    ("Brazil · São Paulo", "dynamodb.sa-east-1.amazonaws.com"),
    ("Asia · Tokyo", "dynamodb.ap-northeast-1.amazonaws.com"),
    ("Asia · Singapore", "dynamodb.ap-southeast-1.amazonaws.com"),
    ("Oceania · Sydney", "dynamodb.ap-southeast-2.amazonaws.com"),
];
const HISTORY: usize = 30;
const TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Clone, Default)]
pub struct RegionStats {
    /// Round trips in milliseconds; `None` is a lost probe.
    pub history: VecDeque<Option<f32>>,
}

impl RegionStats {
    pub fn latest(&self) -> Option<f32> {
        self.history.back().copied().flatten()
    }

    pub fn average(&self) -> Option<f32> {
        let values: Vec<f32> = self.history.iter().flatten().copied().collect();
        (!values.is_empty()).then(|| values.iter().sum::<f32>() / values.len() as f32)
    }

    /// Average change between consecutive round trips: what you feel as stutter.
    pub fn jitter(&self) -> Option<f32> {
        let values: Vec<f32> = self.history.iter().flatten().copied().collect();
        (values.len() >= 2).then(|| {
            values
                .windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .sum::<f32>()
                / (values.len() - 1) as f32
        })
    }

    pub fn loss(&self) -> f32 {
        if self.history.is_empty() {
            0.0
        } else {
            self.history.iter().filter(|value| value.is_none()).count() as f32
                / self.history.len() as f32
        }
    }
}

#[derive(Default)]
struct Shared {
    regions: Vec<RegionStats>,
    active_until: Option<Instant>,
    running: bool,
}

/// Measures latency to every region every few seconds while the Network page is open.
#[derive(Clone, Default)]
pub struct Prober {
    shared: Arc<Mutex<Shared>>,
}

impl Prober {
    /// Keeps probing for a few more seconds, starting the probe thread if needed.
    pub fn keep_alive(&self) {
        let mut shared = self.shared.lock().expect("prober lock");
        shared.active_until = Some(Instant::now() + Duration::from_secs(6));
        if shared.regions.is_empty() {
            shared.regions = vec![RegionStats::default(); REGIONS.len()];
        }
        if !shared.running {
            shared.running = true;
            let shared = Arc::clone(&self.shared);
            std::thread::spawn(move || probe_loop(&shared));
        }
    }

    pub fn regions(&self) -> Vec<RegionStats> {
        self.shared.lock().expect("prober lock").regions.clone()
    }
}

fn probe_loop(shared: &Mutex<Shared>) {
    let mut addresses: Vec<Option<SocketAddr>> = vec![None; REGIONS.len()];
    loop {
        let active = shared
            .lock()
            .expect("prober lock")
            .active_until
            .is_some_and(|until| Instant::now() < until);
        if !active {
            shared.lock().expect("prober lock").running = false;
            return;
        }
        let results: Vec<(Option<SocketAddr>, Option<f32>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = REGIONS
                .iter()
                .zip(&addresses)
                .map(|((_, host), address)| {
                    scope.spawn(move || {
                        let address = address.or_else(|| {
                            (*host, 443)
                                .to_socket_addrs()
                                .ok()?
                                .find(SocketAddr::is_ipv4)
                        });
                        let rtt = address.and_then(tcp_round_trip);
                        (address, rtt)
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or((None, None)))
                .collect()
        });
        {
            let mut shared = shared.lock().expect("prober lock");
            for (index, (address, rtt)) in results.into_iter().enumerate() {
                addresses[index] = address;
                let history = &mut shared.regions[index].history;
                if history.len() == HISTORY {
                    history.pop_front();
                }
                history.push_back(rtt);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Time for a TCP handshake, which is one network round trip.
fn tcp_round_trip(address: SocketAddr) -> Option<f32> {
    let start = Instant::now();
    TcpStream::connect_timeout(&address, TIMEOUT).ok()?;
    Some(start.elapsed().as_secs_f32() * 1000.0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DnsPreset {
    #[default]
    Automatic,
    Cloudflare,
    Google,
    Quad9,
}

impl DnsPreset {
    pub const ALL: [Self; 4] = [Self::Automatic, Self::Cloudflare, Self::Google, Self::Quad9];

    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic",
            Self::Cloudflare => "Cloudflare",
            Self::Google => "Google",
            Self::Quad9 => "Quad9",
        }
    }

    pub fn servers(self) -> &'static [&'static str] {
        match self {
            Self::Automatic => &[],
            Self::Cloudflare => &["1.1.1.1", "1.0.0.1"],
            Self::Google => &["8.8.8.8", "8.8.4.4"],
            Self::Quad9 => &["9.9.9.9", "149.112.112.112"],
        }
    }
}

/// How long each resolver takes to answer, in milliseconds (`None` when it did not).
pub fn dns_benchmark(current: Option<String>) -> Vec<(String, Option<f32>)> {
    let mut targets: Vec<(String, String)> = DnsPreset::ALL[1..]
        .iter()
        .map(|preset| (preset.label().to_owned(), preset.servers()[0].to_owned()))
        .collect();
    if let Some(current) = current.filter(|server| !targets.iter().any(|(_, ip)| ip == server)) {
        targets.insert(0, (format!("Your current DNS ({current})"), current));
    }
    std::thread::scope(|scope| {
        let handles: Vec<_> = targets
            .iter()
            .map(|(name, server)| {
                scope.spawn(move || {
                    let times: Vec<f32> = (0..3)
                        .filter_map(|attempt| dns_query(server, attempt))
                        .collect();
                    let best = times.into_iter().reduce(f32::min);
                    (name.clone(), best)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_default())
            .collect()
    })
}

/// Sends one DNS question for a well-known name and times the answer.
fn dns_query(server: &str, attempt: u16) -> Option<f32> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.set_read_timeout(Some(TIMEOUT)).ok()?;
    let id = 0x5a00 | attempt;
    let mut packet = vec![
        (id >> 8) as u8,
        id as u8,
        0x01,
        0x00,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        0,
    ];
    for label in ["www", "microsoft", "com"] {
        packet.push(label.len() as u8);
        packet.extend_from_slice(label.as_bytes());
    }
    packet.extend_from_slice(&[0, 0, 1, 0, 1]);
    let start = Instant::now();
    socket.send_to(&packet, (server, 53)).ok()?;
    let mut buffer = [0u8; 512];
    let (length, _) = socket.recv_from(&mut buffer).ok()?;
    (length >= 12 && buffer[0..2] == packet[0..2]).then(|| start.elapsed().as_secs_f32() * 1000.0)
}

const ACTIVE_ADAPTER: &str = "$i = (Get-NetRoute -DestinationPrefix '0.0.0.0/0' | Sort-Object RouteMetric | Select-Object -First 1).InterfaceIndex";

/// The first DNS server of the adapter that carries internet traffic.
pub fn current_dns() -> Outcome<String> {
    let output = boost::powershell(&format!(
        "{ACTIVE_ADAPTER}; (Get-DnsClientServerAddress -InterfaceIndex $i -AddressFamily IPv4).ServerAddresses | Select-Object -First 1"
    ))?;
    let server = output.trim();
    if server.is_empty() {
        Err("No DNS server found.".into())
    } else {
        Ok(server.to_owned())
    }
}

/// Switches the internet adapter's DNS servers. Needs administrator permission.
pub fn set_dns(preset: DnsPreset) -> Outcome<String> {
    let change = if preset == DnsPreset::Automatic {
        "Set-DnsClientServerAddress -InterfaceIndex $i -ResetServerAddresses".to_owned()
    } else {
        format!(
            "Set-DnsClientServerAddress -InterfaceIndex $i -ServerAddresses {}",
            preset.servers().join(",")
        )
    };
    let script = format!(
        "$ErrorActionPreference = 'Stop'; {ACTIVE_ADAPTER}; {change}; Clear-DnsClientCache"
    );
    boost::run_elevated(
        "powershell.exe",
        &format!("-NoProfile -WindowStyle Hidden -Command \"{script}\""),
    )?;
    Ok(format!("DNS set to {}.", preset.label()))
}

pub fn flush_dns() -> Outcome<String> {
    boost::run("ipconfig", &["/flushdns"]).map(|_| "DNS cache cleared.".to_owned())
}

/* ---------- Cloudflare WARP (free VPN) ---------- */

pub fn warp_cli() -> Option<PathBuf> {
    let base = std::env::var_os("ProgramFiles")?;
    let path = PathBuf::from(base)
        .join("Cloudflare")
        .join("Cloudflare WARP")
        .join("warp-cli.exe");
    path.is_file().then_some(path)
}

fn warp(args: &[&str]) -> Outcome<String> {
    let cli = warp_cli().ok_or("Cloudflare WARP is not installed.")?;
    boost::run(&cli.to_string_lossy(), args)
}

/// True when WARP reports it is connected.
pub fn warp_connected() -> Outcome<bool> {
    let status = warp(&["status"])?;
    Ok(status.contains("Connected") && !status.contains("Disconnected"))
}

pub fn warp_connect() -> Outcome<String> {
    // First use needs the device registered and the terms accepted.
    let _ = warp(&["--accept-tos", "registration", "new"]);
    warp(&["--accept-tos", "connect"])?;
    Ok("Cloudflare WARP connected.".to_owned())
}

/// Installs WARP with Windows' package manager. Windows may ask for permission.
pub fn install_warp() -> Outcome<String> {
    boost::run(
        "winget",
        &[
            "install",
            "--id",
            "Cloudflare.Warp",
            "--exact",
            "--silent",
            "--accept-source-agreements",
            "--accept-package-agreements",
        ],
    )
    .map_err(|error| format!("Could not install Cloudflare WARP. {error}"))?;
    Ok("Cloudflare WARP installed.".to_owned())
}

pub fn warp_disconnect() -> Outcome<String> {
    warp(&["--accept-tos", "disconnect"])?;
    Ok("Cloudflare WARP disconnected.".to_owned())
}

/* ---------- WireGuard ---------- */

pub fn wireguard_exe() -> Option<PathBuf> {
    let base = std::env::var_os("ProgramFiles")?;
    let path = PathBuf::from(base).join("WireGuard").join("wireguard.exe");
    path.is_file().then_some(path)
}

/// WireGuard names a tunnel after its config file.
pub fn tunnel_name(config: &Path) -> String {
    // Split by hand so Windows paths read the same on every platform.
    let path = config.to_string_lossy();
    let file = path.rsplit(['\\', '/']).next().unwrap_or_default();
    file.strip_suffix(".conf").unwrap_or(file).to_owned()
}

pub fn tunnel_running(config: &Path) -> bool {
    boost::run(
        "sc",
        &["query", &format!("WireGuardTunnel${}", tunnel_name(config))],
    )
    .is_ok_and(|output| output.contains("RUNNING"))
}

pub fn connect_vpn(config: &Path) -> Outcome<String> {
    let exe = wireguard_exe().ok_or("WireGuard is not installed.")?;
    boost::run_elevated(
        &exe.to_string_lossy(),
        &format!("/installtunnelservice \"{}\"", config.display()),
    )?;
    Ok(format!("Connected to {}.", tunnel_name(config)))
}

pub fn disconnect_vpn(config: &Path) -> Outcome<String> {
    let exe = wireguard_exe().ok_or("WireGuard is not installed.")?;
    boost::run_elevated(
        &exe.to_string_lossy(),
        &format!(
            "/uninstalltunnelservice {}",
            quote(&tunnel_name(config)).trim_matches('\'')
        ),
    )?;
    Ok(format!("Disconnected from {}.", tunnel_name(config)))
}

pub fn open_website(url: &str) -> Outcome<()> {
    boost::run("explorer", &[url]).map(|_| ()).or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_stats_summarise_history() {
        let stats = RegionStats {
            history: VecDeque::from(vec![Some(20.0), None, Some(30.0), Some(25.0)]),
        };
        assert_eq!(stats.latest(), Some(25.0));
        assert_eq!(stats.average(), Some(25.0));
        assert_eq!(stats.jitter(), Some(7.5));
        assert_eq!(stats.loss(), 0.25);
    }

    #[test]
    fn tunnel_is_named_after_its_file() {
        assert_eq!(
            tunnel_name(Path::new(r"C:\VPN\gaming-uk.conf")),
            "gaming-uk"
        );
    }
}
