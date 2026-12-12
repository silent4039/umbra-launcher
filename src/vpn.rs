//! Saved VPN locations and the native Windows connection and ping APIs.

use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use uuid::Uuid;

pub const MAX_LOCATIONS: usize = 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Protocol {
    #[default]
    Ikev2,
    Sstp,
}

impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ikev2 => "IKEv2",
            Self::Sstp => "SSTP",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Location {
    pub id: Uuid,
    pub country: String,
    pub name: String,
    pub host: String,
    pub protocol: Protocol,
}

impl Location {
    pub fn new(country: &str, name: &str, host: &str, protocol: Protocol) -> Result<Self, String> {
        let country = country.trim();
        let name = name.trim();
        if country.is_empty()
            || country.chars().count() > 50
            || country.chars().any(char::is_control)
        {
            return Err("Enter a country name up to 50 characters.".into());
        }
        if name.chars().count() > 50 || name.chars().any(char::is_control) {
            return Err("Enter a location label up to 50 characters.".into());
        }
        Ok(Self {
            id: Uuid::new_v4(),
            country: country.into(),
            name: name.into(),
            host: server_address(host)?,
            protocol,
        })
    }

    pub fn title(&self) -> String {
        if self.name.is_empty() {
            self.country.clone()
        } else {
            format!("{} · {}", self.country, self.name)
        }
    }

    #[cfg(windows)]
    fn entry_name(&self) -> String {
        format!("Umbra {}", self.id)
    }
}

fn server_address(value: &str) -> Result<String, String> {
    let value = value.trim();
    let ip = value
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .unwrap_or(value);
    if let Ok(address) = ip.parse::<IpAddr>() {
        return Ok(address.to_string());
    }
    let host = value.trim_end_matches('.').to_ascii_lowercase();
    if host.len() <= 253
        && host.split('.').all(|part| {
            (1..=63).contains(&part.len())
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        Ok(host)
    } else {
        Err("Enter a server hostname or IP address without a URL, port, or password.".into())
    }
}

#[cfg(windows)]
mod windows {
    use super::{Location, Uuid, server_address};
    use crate::boost;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{ERROR_INSUFFICIENT_BUFFER, HANDLE, INVALID_HANDLE_VALUE},
        NetworkManagement::{IpHelper::*, Rras::*},
        Networking::WinSock::{AF_INET6, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN6},
    };

    const ENTRY_PREFIX: &str = "Umbra ";
    const RAS_BUFFER_TOO_SMALL: u32 = 603;
    const RAS_USER_CANCELLED: u32 = 631;

    fn utf16(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }

    fn wide_string(value: &[u16]) -> String {
        String::from_utf16_lossy(value.split(|ch| *ch == 0).next().unwrap_or_default())
    }

    fn ras_error(code: u32) -> String {
        let mut buffer = [0u16; 512];
        // The output buffer has exactly the advertised number of UTF-16 code units.
        if unsafe { RasGetErrorStringW(code, buffer.as_mut_ptr(), buffer.len() as u32) } == 0 {
            return format!("{} (Windows VPN error {code}).", wide_string(&buffer));
        }
        format!("Windows VPN error {code}.")
    }

    fn connections() -> Result<Vec<RASCONNW>, String> {
        let mut entries = vec![RASCONNW {
            dwSize: size_of::<RASCONNW>() as u32,
            ..Default::default()
        }];
        for _ in 0..3 {
            let mut size = std::mem::size_of_val(entries.as_slice()) as u32;
            let mut count = 0;
            // Entries are initialized, correctly aligned, and sized for the advertised buffer.
            let error = unsafe { RasEnumConnectionsW(entries.as_mut_ptr(), &mut size, &mut count) };
            if error == 0 {
                entries.truncate(count as usize);
                return Ok(entries);
            }
            if matches!(error, RAS_BUFFER_TOO_SMALL | ERROR_INSUFFICIENT_BUFFER) {
                entries.resize(size as usize / size_of::<RASCONNW>() + 1, entries[0]);
            } else {
                return Err(ras_error(error));
            }
        }
        Err("Windows VPN connections changed during refresh. Try again.".into())
    }

    pub fn active() -> Result<Vec<Uuid>, String> {
        Ok(connections()?
            .into_iter()
            .filter_map(|entry| {
                let name = entry.szEntryName;
                let id = Uuid::parse_str(wide_string(&name).strip_prefix(ENTRY_PREFIX)?).ok()?;
                let mut status = RASCONNSTATUSW {
                    dwSize: size_of::<RASCONNSTATUSW>() as u32,
                    ..Default::default()
                };
                // The handle was returned by Windows and the status buffer is initialized.
                let result = unsafe { RasGetConnectStatusW(entry.hrasconn, &mut status) };
                (result == 0 && status.rasconnstate == RASCS_Connected).then_some(id)
            })
            .collect())
    }

    fn provision(location: &Location) -> Result<(), String> {
        let host = server_address(&location.host)?;
        let name = boost::quote(&location.entry_name());
        let server = boost::quote(&host);
        let tunnel = location.protocol.label();
        let script = format!(
            "$ErrorActionPreference = 'Stop'; \
             $p = Get-VpnConnection -Name {name} -ErrorAction SilentlyContinue; \
             if ($null -eq $p) {{ \
               $eap = (New-EapConfiguration).EapConfigXmlStream; \
               Add-VpnConnection -Name {name} -ServerAddress {server} -TunnelType {tunnel} \
                 -EncryptionLevel Required -AuthenticationMethod Eap -EapConfigXmlStream $eap \
                 -RememberCredential -Force | Out-Null \
             }} elseif ($p.ServerAddress -ne {server} -or $p.TunnelType -ne '{tunnel}') {{ \
               throw 'This Windows VPN profile was edited outside Umbra. Remove the location and add it again.' \
             }}"
        );
        boost::powershell(&script).map(|_| ())
    }

    pub fn connect(location: &Location) -> Result<String, String> {
        if active()?.iter().any(|id| *id != location.id) {
            return Err(
                "Disconnect the current Umbra VPN before connecting to a different location."
                    .into(),
            );
        }
        provision(location)?;
        let entry = utf16(&location.entry_name());
        let mut dialog = RASDIALDLG {
            dwSize: size_of::<RASDIALDLG>() as u32,
            ..Default::default()
        };
        // The named current-user entry is NUL-terminated and the dialog lives until Windows returns.
        if unsafe { RasDialDlgW(null(), entry.as_ptr(), null(), &mut dialog) } != 0 {
            return Ok(format!("Connected to {}.", location.title()));
        }
        match dialog.dwError {
            0 | RAS_USER_CANCELLED => Ok("Connection cancelled.".into()),
            error => Err(ras_error(error)),
        }
    }

    pub fn disconnect(location: &Location) -> Result<String, String> {
        let name = location.entry_name();
        for entry in connections()? {
            let label = entry.szEntryName;
            if wide_string(&label).eq_ignore_ascii_case(&name) {
                // Only the Windows connection belonging to this Umbra location is disconnected.
                let error = unsafe { RasHangUpW(entry.hrasconn) };
                if error != 0 {
                    return Err(ras_error(error));
                }
            }
        }
        Ok(format!("Disconnect requested for {}.", location.title()))
    }

    pub fn remove(location: &Location) -> Result<String, String> {
        if active()?.contains(&location.id) {
            return Err("Disconnect this location before removing it.".into());
        }
        let name = boost::quote(&location.entry_name());
        boost::powershell(&format!(
            "$ErrorActionPreference = 'Stop'; \
             if (Get-VpnConnection -Name {name} -ErrorAction SilentlyContinue) {{ \
               Remove-VpnConnection -Name {name} -Force \
             }}"
        ))?;
        Ok(format!("Removed {}.", location.title()))
    }

    struct EchoHandle(HANDLE);

    impl Drop for EchoHandle {
        fn drop(&mut self) {
            // This handle is owned by EchoHandle, and is never shared.
            unsafe { IcmpCloseHandle(self.0) };
        }
    }

    pub fn ping(location: &Location) -> Result<Option<u32>, String> {
        let host = server_address(&location.host)?;
        let addresses = (host.as_str(), 0)
            .to_socket_addrs()
            .map_err(|_| "Server address could not be resolved.")?;
        let mut candidates = addresses.take(2).peekable();
        if candidates.peek().is_none() {
            return Err("Server address has no IP address.".into());
        }
        for address in candidates {
            if let Some(result) = (0..2).filter_map(|_| echo(address.ip())).min() {
                return Ok(Some(result));
            }
        }
        Ok(None)
    }

    fn sockaddr(address: Ipv6Addr) -> SOCKADDR_IN6 {
        SOCKADDR_IN6 {
            sin6_family: AF_INET6,
            sin6_addr: IN6_ADDR {
                u: IN6_ADDR_0 {
                    Byte: address.octets(),
                },
            },
            ..Default::default()
        }
    }

    fn echo(address: IpAddr) -> Option<u32> {
        // These Win32 constructors return an owned handle or INVALID_HANDLE_VALUE.
        let handle = unsafe {
            if address.is_ipv4() {
                IcmpCreateFile()
            } else {
                Icmp6CreateFile()
            }
        };
        if handle == INVALID_HANDLE_VALUE || handle.is_null() {
            return None;
        }
        let handle = EchoHandle(handle);
        let data = [0u8; 24];
        let mut buffer = [0usize; 32];
        let reply = buffer.as_mut_ptr().cast();
        let size = size_of_val(&buffer) as u32;
        let length = data.len() as u16;
        match address {
            IpAddr::V4(address) => {
                // Both buffers remain live through the synchronous call; the output is large enough for the reply and payload.
                let count = unsafe {
                    IcmpSendEcho(
                        handle.0,
                        ipv4_wire(address),
                        data.as_ptr().cast(),
                        length,
                        null(),
                        reply,
                        size,
                        1000,
                    )
                };
                if count == 0 {
                    return None;
                }
                let answer = unsafe { reply.cast::<ICMP_ECHO_REPLY>().read_unaligned() };
                (answer.Status == 0).then_some(answer.RoundTripTime)
            }
            IpAddr::V6(address) => {
                // A null event and callback make this synchronous, keeping both addresses and buffers live.
                let count = unsafe {
                    Icmp6SendEcho2(
                        handle.0,
                        null_mut(),
                        None,
                        null(),
                        &sockaddr(Ipv6Addr::UNSPECIFIED),
                        &sockaddr(address),
                        data.as_ptr().cast(),
                        length,
                        null(),
                        reply,
                        size,
                        1000,
                    )
                };
                if count == 0 {
                    return None;
                }
                let answer = unsafe { reply.cast::<ICMPV6_ECHO_REPLY_LH>().read_unaligned() };
                (answer.Status == 0).then_some(answer.RoundTripTime)
            }
        }
    }

    fn ipv4_wire(address: Ipv4Addr) -> u32 {
        u32::from_ne_bytes(address.octets())
    }
}

#[cfg(windows)]
pub use windows::{active, connect, disconnect, ping, remove};

#[cfg(not(windows))]
mod unsupported {
    use super::{Location, Uuid};
    fn unavailable<T>() -> Result<T, String> {
        Err("Native VPN requires Windows.".into())
    }
    pub fn active() -> Result<Vec<Uuid>, String> {
        unavailable()
    }
    pub fn connect(_: &Location) -> Result<String, String> {
        unavailable()
    }
    pub fn disconnect(_: &Location) -> Result<String, String> {
        unavailable()
    }
    pub fn ping(_: &Location) -> Result<Option<u32>, String> {
        unavailable()
    }
    pub fn remove(_: &Location) -> Result<String, String> {
        unavailable()
    }
}

#[cfg(not(windows))]
pub use unsupported::{active, connect, disconnect, ping, remove};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn server_addresses_are_hosts_not_urls_or_commands() {
        assert_eq!(
            server_address(" VPN.Example.COM. ").unwrap(),
            "vpn.example.com"
        );
        assert_eq!(server_address("[2001:db8::1]").unwrap(), "2001:db8::1");
        for invalid in [
            "",
            "https://vpn.example.com",
            "vpn.example.com:443",
            "-server",
            "x'; whoami",
            "vpn..example.com",
        ] {
            assert!(server_address(invalid).is_err(), "{invalid}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_probes_the_saved_server_and_lists_connections() {
        let local = Location::new("Test", "", "127.0.0.1", Protocol::Ikev2).unwrap();
        assert!(ping(&local).unwrap().is_some());
        assert!(active().is_ok());
    }
}
