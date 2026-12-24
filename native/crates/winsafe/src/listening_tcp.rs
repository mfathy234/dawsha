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

/// Outside Windows the owner table is not available.
#[cfg(not(windows))]
pub fn listening_tcp() -> Result<Vec<ListeningTcp>, String> {
    Err("Listening ports can be read only on Windows.".to_string())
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
