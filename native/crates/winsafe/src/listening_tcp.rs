//! Lists the TCP ports that listen on this computer, with the process that owns each one, through the IP Helper table (GetExtendedTcpTable).

use std::net::IpAddr;

/// One listening TCP socket: the bind address, the local port and the owning process id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListeningTcp {
    /// The local address the socket is bound to (`0.0.0.0` or `::` for every interface).
    pub address: IpAddr,
    /// The local port.
    pub port: u16,
    /// The process that owns the socket.
    pub pid: u32,
}

/// Every IPv4 and IPv6 TCP listener, or a plain sentence when Windows did not return the table.
#[cfg(windows)]
pub fn listening_tcp() -> Result<Vec<ListeningTcp>, String> {
    let mut rows = windows_table::v4_listeners()?;
    rows.extend(windows_table::v6_listeners()?);
    Ok(rows)
}

/// Every IPv4 and IPv6 TCP listener of this user's processes, from `lsof`. Those of other users are not told.
#[cfg(unix)]
pub fn listening_tcp() -> Result<Vec<ListeningTcp>, String> {
    let args = ["-nPw", "-iTCP", "-sTCP:LISTEN", "-Fn"];
    // It also fails when nothing listens, so its exit code is no answer.
    crate::unix_processes::output("/usr/sbin/lsof", &args)
        .map(|listed| parse_lsof(&listed))
        .ok_or_else(|| "The open ports could not be read.".to_string())
}

/// Reads `lsof -Fn` lines: `p` and a pid, then `n` and an address for each of its sockets.
#[cfg(unix)]
fn parse_lsof(listed: &str) -> Vec<ListeningTcp> {
    let mut rows = Vec::new();
    let mut pid = 0;
    for line in listed.lines() {
        if let Some(next) = line.strip_prefix('p') {
            pid = next.parse().unwrap_or(0);
            continue;
        }
        let Some((host, port)) = line
            .strip_prefix('n')
            .and_then(|name| name.rsplit_once(':'))
        else {
            continue;
        };
        let host = host.trim_start_matches('[').trim_end_matches(']');
        let host = host.split('%').next().unwrap_or(host);
        let address = if host == "*" {
            Ok(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        } else {
            host.parse()
        };
        if let (Ok(address), Ok(port)) = (address, port.parse()) {
            rows.push(ListeningTcp { address, port, pid });
        }
    }
    rows
}

#[cfg(all(test, unix))]
mod tests {
    use super::parse_lsof;

    #[test]
    fn every_kind_of_address_is_read() {
        let listed = "p10\nf3\nn*:3000\nf4\nn127.0.0.1:3001\np11\nf5\nn[::1]:3002\nf6\nn[fe80::1%en0]:3003\nf7\nnbad\n";
        let rows: Vec<(u32, u16, String)> = parse_lsof(listed)
            .iter()
            .map(|row| (row.pid, row.port, row.address.to_string()))
            .collect();
        assert_eq!(
            rows,
            [
                (10, 3000, "0.0.0.0".to_string()),
                (10, 3001, "127.0.0.1".to_string()),
                (11, 3002, "::1".to_string()),
                (11, 3003, "fe80::1".to_string()),
            ]
        );
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_table {
    use std::mem::size_of;
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};

    use super::ListeningTcp;

    const HEADER_BYTES: usize = size_of::<u32>();
    const ATTEMPTS: usize = 3;

    /// The raw table of one address family, sized by Windows and read again if it grew between the two calls.
    fn table(family: u32) -> Result<Vec<u8>, String> {
        let mut size: u32 = 0;
        let mut buffer: Vec<u8> = Vec::new();
        for _ in 0..ATTEMPTS {
            // SAFETY: with no buffer the call only writes the required size into `size`, a valid local.
            // With a buffer, Windows writes at most `size` bytes into `buffer`, whose length is passed in `size`.
            let code = unsafe {
                if buffer.is_empty() {
                    GetExtendedTcpTable(
                        None,
                        &mut size,
                        false,
                        family,
                        TCP_TABLE_OWNER_PID_LISTENER,
                        0,
                    )
                } else {
                    GetExtendedTcpTable(
                        Some(buffer.as_mut_ptr().cast()),
                        &mut size,
                        false,
                        family,
                        TCP_TABLE_OWNER_PID_LISTENER,
                        0,
                    )
                }
            };
            if code == NO_ERROR.0 {
                let used = usize::try_from(size).unwrap_or(0);
                buffer.truncate(used);
                return Ok(buffer);
            }
            if code != ERROR_INSUFFICIENT_BUFFER.0 {
                return Err("Windows did not let Dawsha read the open ports.".to_string());
            }
            buffer = vec![0u8; usize::try_from(size).unwrap_or(0)];
        }
        Err("Windows did not let Dawsha read the open ports.".to_string())
    }

    fn entry_count(buffer: &[u8]) -> usize {
        buffer
            .get(..HEADER_BYTES)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map(|bytes| usize::try_from(u32::from_ne_bytes(bytes)).unwrap_or(0))
            .unwrap_or(0)
    }

    fn network_port(raw: u32) -> u16 {
        u16::from_be(u16::try_from(raw & 0xffff).unwrap_or(0))
    }

    /// Reads row `index` of a table whose entries follow the entry count. The bytes are checked against the buffer first.
    fn row<T: Copy>(buffer: &[u8], index: usize) -> Option<T> {
        let start = HEADER_BYTES.checked_add(index.checked_mul(size_of::<T>())?)?;
        let end = start.checked_add(size_of::<T>())?;
        if end > buffer.len() {
            return None;
        }
        // SAFETY: the range start..end was checked to lie inside `buffer`, and the read is unaligned because the
        // Vec<u8> carries no alignment for the row type. `T` is a plain C struct of integers and byte arrays,
        // so any bit pattern is a valid value.
        Some(unsafe { std::ptr::read_unaligned(buffer.as_ptr().add(start).cast::<T>()) })
    }

    pub(super) fn v4_listeners() -> Result<Vec<ListeningTcp>, String> {
        let buffer = table(u32::from(AF_INET.0))?;
        let count = entry_count(&buffer);
        Ok((0..count)
            .filter_map(|index| row::<MIB_TCPROW_OWNER_PID>(&buffer, index))
            .map(|entry| ListeningTcp {
                address: IpAddr::V4(Ipv4Addr::from(entry.dwLocalAddr.to_ne_bytes())),
                port: network_port(entry.dwLocalPort),
                pid: entry.dwOwningPid,
            })
            .collect())
    }

    pub(super) fn v6_listeners() -> Result<Vec<ListeningTcp>, String> {
        let buffer = table(u32::from(AF_INET6.0))?;
        let count = entry_count(&buffer);
        Ok((0..count)
            .filter_map(|index| row::<MIB_TCP6ROW_OWNER_PID>(&buffer, index))
            .map(|entry| ListeningTcp {
                address: IpAddr::V6(Ipv6Addr::from(entry.ucLocalAddr)),
                port: network_port(entry.dwLocalPort),
                pid: entry.dwOwningPid,
            })
            .collect())
    }
}
