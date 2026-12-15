//! Windows-only IP Helper and limited process identity boundary.
//!
//! This adapter reads adapter configuration and owner endpoint tables. It
//! never reads packet payloads or process memory and sends ICMP only when its
//! caller has already accepted a user-started probe request.

use super::*;
use std::ffi::c_void;
use std::mem::{align_of, size_of};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::ptr;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW, ERROR_INSUFFICIENT_BUFFER,
    ERROR_SUCCESS, ERROR_TIMEOUT, FILETIME, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
    STILL_ACTIVE,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetBestRoute2, GetExtendedTcpTable,
    GetExtendedUdpTable, GetIfEntry2, ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH,
    IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_GATEWAY_ADDRESS_LH, IP_ADAPTER_UNICAST_ADDRESS_LH,
    IP_DEST_HOST_UNREACHABLE, IP_DEST_NET_UNREACHABLE, IP_DEST_PORT_UNREACHABLE,
    IP_DEST_PROT_UNREACHABLE, IP_REQ_TIMED_OUT, IP_SUCCESS, IP_TTL_EXPIRED_TRANSIT, MIB_IF_ROW2,
    MIB_IPFORWARD_ROW2, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID,
    MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows_sys::Win32::NetworkManagement::Ndis::NET_IF_OPER_STATUS_UP;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN6, SOCKADDR_INET,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};

const INITIAL_ADAPTER_BUFFER_BYTES: usize = 16 * 1024;
const MAX_ADAPTER_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_BUFFER_RETRIES: usize = 4;
const MAX_ADDRESS_NODES: usize = 256;
const MAX_NAME_UNITS: usize = 256;
const MAX_PROCESS_IMAGE_UNITS: usize = 32_768;
const MAX_PROBE_REPLY_BYTES: usize = 256;
const MAX_PROBE_TIMEOUT_MS: u32 = super::MAX_PROBE_TIMEOUT_MS;

pub fn awake_time_100ns() -> Result<u64, String> {
    let mut value = 0_u64;
    // SAFETY: `value` is a valid writable output pointer for the duration of
    // the call. QueryUnbiasedInterruptTime is read-only and available on the
    // supported Windows versions.
    if unsafe { QueryUnbiasedInterruptTime(&mut value) } == 0 {
        // SAFETY: GetLastError reads the calling thread's last-error state and
        // has no pointer arguments.
        let error = unsafe { GetLastError() };
        return Err(format!(
            "Could not read the Windows awake-time clock (error {error})."
        ));
    }
    Ok(value)
}

struct AlignedBuffer {
    words: Vec<u64>,
    bytes: usize,
}

impl AlignedBuffer {
    fn new(bytes: usize) -> Result<Self, String> {
        if bytes == 0 || bytes > MAX_TABLE_BYTES {
            return Err("Windows endpoint table exceeded the 4 MiB safety bound.".into());
        }
        let word_count = bytes
            .checked_add(size_of::<u64>() - 1)
            .ok_or_else(|| "Windows endpoint table size overflowed.".to_string())?
            / size_of::<u64>();
        let words = vec![0_u64; word_count];
        let bytes = words
            .len()
            .checked_mul(size_of::<u64>())
            .ok_or_else(|| "Windows endpoint table allocation overflowed.".to_string())?;
        Ok(Self { words, bytes })
    }

    fn as_mut_ptr(&mut self) -> *mut c_void {
        self.words.as_mut_ptr().cast()
    }

    fn as_ptr(&self) -> *const u8 {
        self.words.as_ptr().cast()
    }
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: the handle is non-null, was returned by OpenProcess or
            // an ICMP CreateFile API, and this wrapper closes it exactly once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

struct WindowProcessIds {
    pids: Vec<u32>,
    truncated: bool,
}

unsafe extern "system" fn collect_window_process_id(hwnd: HWND, parameter: isize) -> i32 {
    if parameter == 0 {
        return 0;
    }
    // SAFETY: EnumWindows is synchronous, and `parameter` points to the live
    // WindowProcessIds value supplied by `window_process_ids`.
    let output = unsafe { &mut *(parameter as *mut WindowProcessIds) };
    let mut pid = 0_u32;
    // SAFETY: hwnd is supplied by EnumWindows and pid points to a writable
    // local u32 for the duration of this call.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 || output.pids.contains(&pid) {
        return 1;
    }
    if output.pids.len() == MAX_PROCESS_CANDIDATES {
        output.truncated = true;
        return 0;
    }
    output.pids.push(pid);
    1
}

fn window_process_ids() -> Result<WindowProcessIds, String> {
    let mut output = WindowProcessIds {
        pids: Vec::new(),
        truncated: false,
    };
    let parameter = (&mut output as *mut WindowProcessIds) as isize;
    // SAFETY: the callback only writes to `output`, which remains live until
    // EnumWindows returns. It does not retain HWNDs or install a callback.
    let ok = unsafe {
        EnumWindows(
            Some(collect_window_process_id as unsafe extern "system" fn(HWND, isize) -> i32),
            parameter,
        )
    };
    if ok == 0 && !output.truncated {
        // SAFETY: GetLastError reads the calling thread's last-error state and
        // has no pointer arguments.
        let error = unsafe { GetLastError() };
        return Err(format!(
            "Could not enumerate top-level window owners (Win32 {error})."
        ));
    }
    output.pids.sort_unstable();
    Ok(output)
}

pub fn collect_adapters() -> AdapterSnapshot {
    match collect_adapter_rows() {
        Ok((adapters, truncated, reason)) => AdapterSnapshot {
            status: CollectionStatus::Available,
            adapters,
            truncated,
            reason,
        },
        Err(error) => AdapterSnapshot {
            status: if error.code == Some(ERROR_ACCESS_DENIED) {
                CollectionStatus::PermissionDenied
            } else if error.code == Some(ERROR_SUCCESS) {
                CollectionStatus::Unavailable
            } else {
                CollectionStatus::Error
            },
            adapters: Vec::new(),
            truncated: false,
            reason: Some(error.message),
        },
    }
}

struct AdapterError {
    code: Option<u32>,
    message: String,
}

fn collect_adapter_rows() -> Result<(Vec<NetworkAdapter>, bool, Option<String>), AdapterError> {
    let mut requested = INITIAL_ADAPTER_BUFFER_BYTES;
    for _ in 0..MAX_BUFFER_RETRIES {
        if requested > MAX_ADAPTER_BUFFER_BYTES {
            return Err(AdapterError {
                code: None,
                message: "Adapter list exceeded the 1 MiB safety bound.".into(),
            });
        }
        let mut storage = vec![0_u64; requested.div_ceil(size_of::<u64>())];
        let buffer_bytes = storage.len() * size_of::<u64>();
        let mut size = u32::try_from(buffer_bytes).map_err(|_| AdapterError {
            code: None,
            message: "Adapter buffer size does not fit the Windows API.".into(),
        })?;
        // SAFETY: `storage` is 8-byte aligned, sized, writable memory. The
        // reserved argument is null as required by GetAdaptersAddresses.
        let result = unsafe {
            GetAdaptersAddresses(
                u32::from(AF_UNSPEC),
                GAA_FLAG_INCLUDE_GATEWAYS
                    | GAA_FLAG_SKIP_ANYCAST
                    | GAA_FLAG_SKIP_MULTICAST
                    | GAA_FLAG_SKIP_DNS_SERVER,
                ptr::null(),
                storage.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>(),
                &mut size,
            )
        };
        if result == ERROR_BUFFER_OVERFLOW {
            requested = usize::try_from(size).unwrap_or(MAX_ADAPTER_BUFFER_BYTES + 1);
            continue;
        }
        if result != ERROR_SUCCESS {
            return Err(AdapterError {
                code: Some(result),
                message: format!("GetAdaptersAddresses failed with Win32 error {result}."),
            });
        }
        if usize::try_from(size).unwrap_or(usize::MAX) > buffer_bytes {
            return Err(AdapterError {
                code: None,
                message: "Windows returned an adapter length beyond its supplied buffer.".into(),
            });
        }
        // SAFETY: the linked nodes are checked against this allocation before
        // any node or nested sockaddr is read.
        return unsafe { parse_adapter_buffer(storage.as_mut_ptr().cast(), buffer_bytes) };
    }
    Err(AdapterError {
        code: None,
        message: "Adapter list changed repeatedly while its bounded buffer was resized.".into(),
    })
}

unsafe fn parse_adapter_buffer(
    base: *mut IP_ADAPTER_ADDRESSES_LH,
    bytes: usize,
) -> Result<(Vec<NetworkAdapter>, bool, Option<String>), AdapterError> {
    let start = base as usize;
    let end = start.checked_add(bytes).ok_or_else(|| AdapterError {
        code: None,
        message: "Adapter buffer address overflowed.".into(),
    })?;
    let mut adapters = Vec::new();
    let mut next = base;
    let mut visited = 0;
    let mut truncated = false;
    let mut partial_link_info = false;
    while !next.is_null() {
        if visited == MAX_ADAPTERS {
            truncated = true;
            break;
        }
        visited += 1;
        if !pointer_in_buffer(next, start, end) {
            return Err(AdapterError {
                code: None,
                message: "Windows returned an adapter node outside the supplied buffer.".into(),
            });
        }
        // SAFETY: pointer_in_buffer confirms the full structure is in the
        // aligned GetAdaptersAddresses allocation.
        let row = unsafe { &*next };
        // SAFETY: the API supplied FriendlyName inside the bounded adapter
        // allocation; read_wide_string checks its range, alignment, and end.
        let name = unsafe { read_wide_string(row.FriendlyName, start, end) }
            .unwrap_or_else(|| "Network adapter".into());
        // SAFETY: GetAdaptersAddresses initialized the adapter's LUID union.
        let luid = unsafe { row.Luid.Value };
        let id = format!("luid-{luid:016x}");
        // SAFETY: GetAdaptersAddresses initialized the aliased interface-index
        // member for the adapter node.
        let interface_index = unsafe { row.Anonymous1.Anonymous.IfIndex };
        // SAFETY: the API-provided list is inside this bounded buffer; the
        // helper validates each node and sockaddr before reading it.
        let mut addresses = unsafe { collect_address_chain(row.FirstUnicastAddress, start, end)? };
        addresses.sort_by_key(|address| (address.address, address.prefix_length));
        addresses.dedup();
        // SAFETY: the API-provided list is inside this bounded buffer; the
        // helper validates each node and sockaddr before reading it.
        let mut gateways = unsafe { collect_gateway_chain(row.FirstGatewayAddress, start, end)? };
        gateways.sort_unstable();
        gateways.dedup();
        let mut status = if row.OperStatus == NET_IF_OPER_STATUS_UP {
            InterfaceStatus::Up
        } else {
            InterfaceStatus::Down
        };
        let mut link_speed_bps = None;
        let mut interface_row = MIB_IF_ROW2 {
            InterfaceLuid: row.Luid,
            ..Default::default()
        };
        // SAFETY: interface_row is a valid writable MIB_IF_ROW2. Its LUID came
        // from the adapter node returned by the same local API snapshot.
        let result = unsafe { GetIfEntry2(&mut interface_row) };
        if result == ERROR_SUCCESS {
            status = if interface_row.OperStatus == NET_IF_OPER_STATUS_UP {
                InterfaceStatus::Up
            } else {
                InterfaceStatus::Down
            };
            if status == InterfaceStatus::Up {
                let speed = interface_row.TransmitLinkSpeed;
                if speed > 0 {
                    link_speed_bps = Some(speed);
                }
            }
        } else {
            partial_link_info = true;
        }
        adapters.push(NetworkAdapter {
            id,
            interface_index,
            name,
            status,
            link_speed_bps,
            addresses,
            gateways,
        });
        next = row.Next;
    }
    adapters.sort_by(|left, right| left.id.cmp(&right.id));
    let reason = if partial_link_info {
        Some("Interface status or link speed is unavailable for one or more adapters.".into())
    } else if truncated {
        Some("Adapter list was capped at 64 interfaces.".into())
    } else {
        None
    };
    Ok((adapters, truncated, reason))
}

unsafe fn collect_address_chain(
    mut node: *mut IP_ADAPTER_UNICAST_ADDRESS_LH,
    start: usize,
    end: usize,
) -> Result<Vec<AdapterAddress>, AdapterError> {
    let mut addresses = Vec::new();
    for _ in 0..MAX_ADDRESS_NODES {
        if node.is_null() {
            return Ok(addresses);
        }
        if !pointer_in_buffer(node, start, end) {
            return Err(AdapterError {
                code: None,
                message: "Windows returned a unicast address outside the adapter buffer.".into(),
            });
        }
        // SAFETY: the complete node is bounded by the adapter buffer.
        let row = unsafe { &*node };
        // SAFETY: the sockaddr pointer and its complete length are checked
        // against the adapter allocation before parsing.
        if let Some(address) = unsafe { parse_socket_address(&row.Address, start, end) } {
            addresses.push(AdapterAddress {
                address,
                prefix_length: row.OnLinkPrefixLength.min(128),
            });
        }
        node = row.Next;
    }
    if node.is_null() {
        Ok(addresses)
    } else {
        Err(AdapterError {
            code: None,
            message: "Unicast address list exceeded the 256-node safety bound.".into(),
        })
    }
}

unsafe fn collect_gateway_chain(
    mut node: *mut IP_ADAPTER_GATEWAY_ADDRESS_LH,
    start: usize,
    end: usize,
) -> Result<Vec<NetworkAddress>, AdapterError> {
    let mut gateways = Vec::new();
    for _ in 0..MAX_ADDRESS_NODES {
        if node.is_null() {
            return Ok(gateways);
        }
        if !pointer_in_buffer(node, start, end) {
            return Err(AdapterError {
                code: None,
                message: "Windows returned a gateway outside the adapter buffer.".into(),
            });
        }
        // SAFETY: the complete node is bounded by the adapter buffer.
        let row = unsafe { &*node };
        // SAFETY: the sockaddr pointer and its complete length are checked
        // against the adapter allocation before parsing.
        if let Some(address) = unsafe { parse_socket_address(&row.Address, start, end) } {
            gateways.push(address);
        }
        node = row.Next;
    }
    if node.is_null() {
        Ok(gateways)
    } else {
        Err(AdapterError {
            code: None,
            message: "Gateway list exceeded the 256-node safety bound.".into(),
        })
    }
}

unsafe fn parse_socket_address(
    socket: &windows_sys::Win32::Networking::WinSock::SOCKET_ADDRESS,
    start: usize,
    end: usize,
) -> Option<NetworkAddress> {
    let address = socket.lpSockaddr;
    if address.is_null() || socket.iSockaddrLength < 2 {
        return None;
    }
    let family = address.cast::<u16>();
    if !pointer_in_range(family.cast(), size_of::<u16>(), start, end) {
        return None;
    }
    // SAFETY: family is aligned for u16 and fully in the adapter buffer.
    match unsafe { ptr::read_unaligned(family) } {
        AF_INET
            if socket.iSockaddrLength as usize
                >= size_of::<windows_sys::Win32::Networking::WinSock::SOCKADDR_IN>() =>
        {
            if !pointer_in_range(
                address.cast(),
                size_of::<windows_sys::Win32::Networking::WinSock::SOCKADDR_IN>(),
                start,
                end,
            ) {
                return None;
            }
            // SAFETY: the length and buffer checks cover the sockaddr.
            let row = unsafe {
                ptr::read_unaligned(
                    address.cast::<windows_sys::Win32::Networking::WinSock::SOCKADDR_IN>(),
                )
            };
            // SAFETY: the address was read as SOCKADDR_IN and the IPv4 S_addr
            // member is the corresponding initialized union representation.
            let octets = unsafe { row.sin_addr.S_un.S_addr.to_ne_bytes() };
            Some(NetworkAddress::new(IpAddr::V4(Ipv4Addr::from(octets))))
        }
        AF_INET6 if socket.iSockaddrLength as usize >= size_of::<SOCKADDR_IN6>() => {
            if !pointer_in_range(address.cast(), size_of::<SOCKADDR_IN6>(), start, end) {
                return None;
            }
            // SAFETY: the length and buffer checks cover the sockaddr.
            let row = unsafe { ptr::read_unaligned(address.cast::<SOCKADDR_IN6>()) };
            // SAFETY: the address was read as SOCKADDR_IN6 and its 16-byte
            // address member was initialized by the Windows API.
            let octets = unsafe { row.sin6_addr.u.Byte };
            // SAFETY: the SOCKADDR_IN6 union includes the initialized scope id
            // field returned with this IPv6 address.
            let scope_id = unsafe { row.Anonymous.sin6_scope_id };
            Some(NetworkAddress {
                ip: IpAddr::V6(Ipv6Addr::from(octets)),
                scope_id,
            })
        }
        _ => None,
    }
}

unsafe fn read_wide_string(pointer: *const u16, start: usize, end: usize) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let address = pointer as usize;
    if address < start || address >= end || !address.is_multiple_of(align_of::<u16>()) {
        return None;
    }
    let max_units = ((end - address) / size_of::<u16>()).min(MAX_NAME_UNITS);
    // SAFETY: the complete bounded slice is inside the live GAA allocation.
    let units = unsafe { std::slice::from_raw_parts(pointer, max_units) };
    let length = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(max_units);
    Some(String::from_utf16_lossy(&units[..length]))
}

fn pointer_in_buffer<T>(pointer: *const T, start: usize, end: usize) -> bool {
    pointer_in_range(pointer.cast(), size_of::<T>(), start, end)
        && (pointer as usize).is_multiple_of(align_of::<T>())
}

fn pointer_in_range(pointer: *const u8, size: usize, start: usize, end: usize) -> bool {
    let address = pointer as usize;
    address >= start
        && address
            .checked_add(size)
            .is_some_and(|finish| finish <= end)
}

pub fn collect_sky_endpoints() -> EndpointSnapshot {
    let window_ids = match window_process_ids() {
        Ok(value) => value,
        Err(reason) => {
            return empty_endpoints(EndpointStatus::Error, reason);
        }
    };
    if window_ids.truncated {
        return empty_endpoints(
            EndpointStatus::Unverified,
            "Top-level window process candidates exceeded the 128-process safety bound; Sky.exe attribution is unavailable.".into(),
        );
    }
    if window_ids.pids.is_empty() {
        return empty_endpoints(
            EndpointStatus::NotObserved,
            "No top-level window process was observed; Sky.exe endpoint state is not observed."
                .into(),
        );
    }

    let mut verified = Vec::new();
    let mut denied = false;
    for pid in window_ids.pids {
        match query_process_identity(pid) {
            Ok(Some(identity)) => verified.push(identity),
            Ok(None) => {}
            Err(ProcessQueryError::AccessDenied) => denied = true,
            Err(ProcessQueryError::Unavailable) => {}
        }
    }
    verified.sort_by_key(|process| (process.pid, process.creation_time_filetime));
    verified.dedup_by_key(|process| (process.pid, process.creation_time_filetime));
    if verified.is_empty() {
        if denied {
            return empty_endpoints(
                EndpointStatus::Unverified,
                "Windows denied the limited process identity query; Sky.exe connections were not attributed.".into(),
            );
        }
        return empty_endpoints(
            EndpointStatus::NotObserved,
            "No windowed process with the verified executable basename Sky.exe was observed."
                .into(),
        );
    }
    if denied || verified.len() != 1 {
        return EndpointSnapshot {
            status: EndpointStatus::Ambiguous,
            processes: Vec::new(),
            tcp: Vec::new(),
            udp: Vec::new(),
            truncated: false,
            reason: Some(if denied {
                "At least one window process identity could not be verified, so Sky.exe endpoint attribution is withheld.".into()
            } else {
                "More than one Sky.exe process identity was observed; endpoint attribution is withheld.".into()
            }),
        };
    }
    let process = verified.pop().expect("exactly one process was verified");
    let tcp4 = match query_table(|buffer, size| {
        // SAFETY: query_table supplies an aligned bounded output buffer and a
        // writable byte count; the address family and table class are valid.
        unsafe {
            GetExtendedTcpTable(
                buffer,
                size,
                1,
                u32::from(AF_INET),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    }) {
        Ok(table) => table,
        Err(error) => return endpoint_error(error),
    };
    let tcp6 = match query_table(|buffer, size| {
        // SAFETY: query_table supplies an aligned bounded output buffer and a
        // writable byte count; the address family and table class are valid.
        unsafe {
            GetExtendedTcpTable(
                buffer,
                size,
                1,
                u32::from(AF_INET6),
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        }
    }) {
        Ok(table) => table,
        Err(error) => return endpoint_error(error),
    };
    let udp4 = match query_table(|buffer, size| {
        // SAFETY: query_table supplies an aligned bounded output buffer and a
        // writable byte count; the address family and table class are valid.
        unsafe { GetExtendedUdpTable(buffer, size, 1, u32::from(AF_INET), UDP_TABLE_OWNER_PID, 0) }
    }) {
        Ok(table) => table,
        Err(error) => return endpoint_error(error),
    };
    let udp6 = match query_table(|buffer, size| {
        // SAFETY: query_table supplies an aligned bounded output buffer and a
        // writable byte count; the address family and table class are valid.
        unsafe { GetExtendedUdpTable(buffer, size, 1, u32::from(AF_INET6), UDP_TABLE_OWNER_PID, 0) }
    }) {
        Ok(table) => table,
        Err(error) => return endpoint_error(error),
    };
    let process_handle = match open_process(process.pid) {
        Ok(handle) => handle,
        Err(ProcessQueryError::AccessDenied) => {
            return empty_endpoints(
                EndpointStatus::PermissionDenied,
                "Windows denied revalidation of the Sky.exe process identity; its endpoints were not attributed.".into(),
            );
        }
        Err(ProcessQueryError::Unavailable) => {
            return empty_endpoints(
                EndpointStatus::Unverified,
                "Sky.exe exited or changed while endpoint tables were being collected.".into(),
            );
        }
    };
    if !process_is_same(&process_handle.0, &process) {
        return empty_endpoints(
            EndpointStatus::Unverified,
            "Sky.exe identity could not be revalidated after endpoint collection.".into(),
        );
    }
    let mut tcp = Vec::new();
    let mut udp = Vec::new();
    let mut truncated = false;
    // SAFETY: every table came from the bounded aligned owner-table query;
    // each append helper checks the count and buffer extent before row reads.
    let parsed = unsafe {
        append_tcp4(&tcp4, &process, &mut tcp, &mut truncated)
            .and_then(|()| append_tcp6(&tcp6, &process, &mut tcp, &mut truncated))
            .and_then(|()| append_udp4(&udp4, &process, &mut udp, &mut truncated))
            .and_then(|()| append_udp6(&udp6, &process, &mut udp, &mut truncated))
    };
    if let Err(reason) = parsed {
        return empty_endpoints(EndpointStatus::Error, reason);
    }
    tcp.sort_by(|left, right| {
        (
            left.local_address,
            left.local_port,
            left.remote_address,
            left.remote_port,
            left.state,
        )
            .cmp(&(
                right.local_address,
                right.local_port,
                right.remote_address,
                right.remote_port,
                right.state,
            ))
    });
    udp.sort_by_key(|binding| (binding.local_address, binding.local_port));
    if tcp.len() > MAX_ENDPOINTS {
        tcp.truncate(MAX_ENDPOINTS);
        truncated = true;
    }
    if udp.len() > MAX_ENDPOINTS {
        udp.truncate(MAX_ENDPOINTS);
        truncated = true;
    }
    let reason = truncated.then(|| "Endpoint list was capped at 128 rows per transport.".into());
    EndpointSnapshot {
        status: EndpointStatus::Observed,
        processes: vec![process],
        tcp,
        udp,
        truncated,
        reason,
    }
}

fn empty_endpoints(status: EndpointStatus, reason: String) -> EndpointSnapshot {
    EndpointSnapshot {
        status,
        processes: Vec::new(),
        tcp: Vec::new(),
        udp: Vec::new(),
        truncated: false,
        reason: Some(reason),
    }
}

fn endpoint_error(error: TableError) -> EndpointSnapshot {
    let status = if error.code == Some(ERROR_ACCESS_DENIED) {
        EndpointStatus::PermissionDenied
    } else {
        EndpointStatus::Error
    };
    empty_endpoints(status, error.message)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProcessQueryError {
    AccessDenied,
    Unavailable,
}

fn open_process(pid: u32) -> Result<OwnedHandle, ProcessQueryError> {
    // SAFETY: OpenProcess receives only a PID from EnumWindows and the
    // read-only PROCESS_QUERY_LIMITED_INFORMATION right.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        // SAFETY: GetLastError reads the calling thread's last-error state and
        // has no pointer arguments.
        let code = unsafe { GetLastError() };
        return Err(if code == ERROR_ACCESS_DENIED {
            ProcessQueryError::AccessDenied
        } else {
            ProcessQueryError::Unavailable
        });
    }
    Ok(OwnedHandle(handle))
}

fn query_process_identity(pid: u32) -> Result<Option<SkyProcessIdentity>, ProcessQueryError> {
    let handle = open_process(pid)?;
    let Some((path, creation_time_filetime)) = process_details(handle.0) else {
        return Err(ProcessQueryError::Unavailable);
    };
    let basename = path.rsplit(['\\', '/']).next().unwrap_or_default();
    if !basename.eq_ignore_ascii_case("Sky.exe") {
        return Ok(None);
    }
    if !process_is_live(handle.0) {
        return Err(ProcessQueryError::Unavailable);
    }
    Ok(Some(SkyProcessIdentity {
        pid,
        creation_time_filetime,
        executable_name: "Sky.exe".into(),
    }))
}

fn process_details(handle: HANDLE) -> Option<(String, u64)> {
    let mut image = vec![0_u16; MAX_PROCESS_IMAGE_UNITS];
    let mut length = u32::try_from(image.len()).ok()?;
    // SAFETY: `image` is writable and length is its capacity in UTF-16 units.
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, image.as_mut_ptr(), &mut length) };
    if ok == 0 || length == 0 || length as usize > image.len() {
        return None;
    }
    image.truncate(length as usize);
    let path = String::from_utf16_lossy(&image);
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: all FILETIME outputs are valid writable locals.
    let ok = unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    let filetime = (u64::from(creation.dwHighDateTime) << 32) | u64::from(creation.dwLowDateTime);
    Some((path, filetime))
}

fn process_is_live(handle: HANDLE) -> bool {
    let mut exit_code = 0_u32;
    // SAFETY: exit_code is a valid writable u32 and handle is still owned.
    unsafe { GetExitCodeProcess(handle, &mut exit_code) != 0 && exit_code == STILL_ACTIVE as u32 }
}

fn process_is_same(handle: &HANDLE, expected: &SkyProcessIdentity) -> bool {
    process_is_live(*handle)
        && process_details(*handle).is_some_and(|(path, creation)| {
            path.rsplit(['\\', '/'])
                .next()
                .is_some_and(|name| name.eq_ignore_ascii_case("Sky.exe"))
                && creation == expected.creation_time_filetime
        })
}

struct TableError {
    code: Option<u32>,
    message: String,
}

fn query_table(
    mut query: impl FnMut(*mut c_void, *mut u32) -> u32,
) -> Result<AlignedBuffer, TableError> {
    let mut requested = 0_u32;
    let result = query(ptr::null_mut(), &mut requested);
    if result != ERROR_INSUFFICIENT_BUFFER && result != ERROR_SUCCESS {
        return Err(TableError {
            code: Some(result),
            message: format!("Windows endpoint table query failed with error {result}."),
        });
    }
    if requested == 0 {
        requested = size_of::<u32>() as u32;
    }
    for _ in 0..MAX_BUFFER_RETRIES {
        let requested_usize = requested as usize;
        if requested_usize > MAX_TABLE_BYTES {
            return Err(TableError {
                code: None,
                message: "Windows endpoint table exceeded the 4 MiB safety bound.".into(),
            });
        }
        let mut buffer = AlignedBuffer::new(requested_usize).map_err(|message| TableError {
            code: None,
            message,
        })?;
        let mut supplied = u32::try_from(buffer.bytes).map_err(|_| TableError {
            code: None,
            message: "Windows endpoint table allocation is too large.".into(),
        })?;
        let result = query(buffer.as_mut_ptr(), &mut supplied);
        if result == ERROR_SUCCESS {
            return Ok(buffer);
        }
        if result != ERROR_INSUFFICIENT_BUFFER {
            return Err(TableError {
                code: Some(result),
                message: format!("Windows endpoint table query failed with error {result}."),
            });
        }
        if supplied <= requested {
            return Err(TableError {
                code: Some(result),
                message: "Windows endpoint table changed size without a larger retry bound.".into(),
            });
        }
        requested = supplied;
    }
    Err(TableError {
        code: None,
        message: "Windows endpoint table changed repeatedly while its bounded buffer was resized."
            .into(),
    })
}

unsafe fn table_rows<T>(buffer: &AlignedBuffer) -> Result<(*const T, usize), String> {
    if buffer.bytes < size_of::<u32>() {
        return Err("Windows returned an endpoint table shorter than its row count.".into());
    }
    let base = buffer.as_ptr();
    // SAFETY: the aligned table buffer contains at least a u32 header.
    let count = unsafe { ptr::read_unaligned(base.cast::<u32>()) } as usize;
    let row_bytes = count
        .checked_mul(size_of::<T>())
        .and_then(|bytes| bytes.checked_add(size_of::<u32>()))
        .ok_or_else(|| "Windows endpoint row count overflowed its buffer size.".to_string())?;
    if row_bytes > buffer.bytes {
        return Err("Windows endpoint row count exceeded its supplied buffer.".into());
    }
    // SAFETY: the buffer has a complete count header and the pointer advances
    // by exactly that header size within its live allocation.
    let rows = unsafe { base.add(size_of::<u32>()).cast::<T>() };
    if !(rows as usize).is_multiple_of(align_of::<T>()) {
        return Err("Windows endpoint rows are not naturally aligned.".into());
    }
    Ok((rows, count))
}

unsafe fn append_tcp4(
    table: &AlignedBuffer,
    process: &SkyProcessIdentity,
    output: &mut Vec<TcpConnection>,
    truncated: &mut bool,
) -> Result<(), String> {
    // SAFETY: table_rows validates the bounded API response before returning
    // a row pointer and count.
    let (rows, count) = unsafe { table_rows::<MIB_TCPROW_OWNER_PID>(table)? };
    for index in 0..count {
        // SAFETY: table_rows verified the complete row array and index is bounded.
        let row = unsafe { ptr::read_unaligned(rows.add(index)) };
        if row.dwOwningPid != process.pid {
            continue;
        }
        if output.len() == MAX_ENDPOINTS + 1 {
            *truncated = true;
            continue;
        }
        let remote = ipv4_from_windows(row.dwRemoteAddr);
        let remote_port = host_port(row.dwRemotePort);
        output.push(TcpConnection {
            process: process.clone(),
            local_address: NetworkAddress::new(IpAddr::V4(ipv4_from_windows(row.dwLocalAddr))),
            local_port: host_port(row.dwLocalPort),
            remote_address: (!remote.is_unspecified() && remote_port != 0)
                .then_some(NetworkAddress::new(IpAddr::V4(remote))),
            remote_port: (remote_port != 0).then_some(remote_port),
            state: tcp_state(row.dwState),
        });
    }
    Ok(())
}

unsafe fn append_tcp6(
    table: &AlignedBuffer,
    process: &SkyProcessIdentity,
    output: &mut Vec<TcpConnection>,
    truncated: &mut bool,
) -> Result<(), String> {
    // SAFETY: table_rows validates the bounded API response before returning
    // a row pointer and count.
    let (rows, count) = unsafe { table_rows::<MIB_TCP6ROW_OWNER_PID>(table)? };
    for index in 0..count {
        // SAFETY: table_rows verified the complete row array and index is bounded.
        let row = unsafe { ptr::read_unaligned(rows.add(index)) };
        if row.dwOwningPid != process.pid {
            continue;
        }
        if output.len() == MAX_ENDPOINTS + 1 {
            *truncated = true;
            continue;
        }
        let remote = Ipv6Addr::from(row.ucRemoteAddr);
        let remote_port = host_port(row.dwRemotePort);
        output.push(TcpConnection {
            process: process.clone(),
            local_address: NetworkAddress {
                ip: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                scope_id: row.dwLocalScopeId,
            },
            local_port: host_port(row.dwLocalPort),
            remote_address: (!remote.is_unspecified() && remote_port != 0).then_some(
                NetworkAddress {
                    ip: IpAddr::V6(remote),
                    scope_id: row.dwRemoteScopeId,
                },
            ),
            remote_port: (remote_port != 0).then_some(remote_port),
            state: tcp_state(row.dwState),
        });
    }
    Ok(())
}

unsafe fn append_udp4(
    table: &AlignedBuffer,
    process: &SkyProcessIdentity,
    output: &mut Vec<UdpBinding>,
    truncated: &mut bool,
) -> Result<(), String> {
    // SAFETY: table_rows validates the bounded API response before returning
    // a row pointer and count.
    let (rows, count) = unsafe { table_rows::<MIB_UDPROW_OWNER_PID>(table)? };
    for index in 0..count {
        // SAFETY: table_rows verified the complete row array and index is bounded.
        let row = unsafe { ptr::read_unaligned(rows.add(index)) };
        if row.dwOwningPid != process.pid {
            continue;
        }
        if output.len() == MAX_ENDPOINTS + 1 {
            *truncated = true;
            continue;
        }
        output.push(UdpBinding {
            process: process.clone(),
            local_address: NetworkAddress::new(IpAddr::V4(ipv4_from_windows(row.dwLocalAddr))),
            local_port: host_port(row.dwLocalPort),
        });
    }
    Ok(())
}

unsafe fn append_udp6(
    table: &AlignedBuffer,
    process: &SkyProcessIdentity,
    output: &mut Vec<UdpBinding>,
    truncated: &mut bool,
) -> Result<(), String> {
    // SAFETY: table_rows validates the bounded API response before returning
    // a row pointer and count.
    let (rows, count) = unsafe { table_rows::<MIB_UDP6ROW_OWNER_PID>(table)? };
    for index in 0..count {
        // SAFETY: table_rows verified the complete row array and index is bounded.
        let row = unsafe { ptr::read_unaligned(rows.add(index)) };
        if row.dwOwningPid != process.pid {
            continue;
        }
        if output.len() == MAX_ENDPOINTS + 1 {
            *truncated = true;
            continue;
        }
        output.push(UdpBinding {
            process: process.clone(),
            local_address: NetworkAddress {
                ip: IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                scope_id: row.dwLocalScopeId,
            },
            local_port: host_port(row.dwLocalPort),
        });
    }
    Ok(())
}

fn ipv4_from_windows(raw: u32) -> Ipv4Addr {
    Ipv4Addr::from(raw.to_ne_bytes())
}

fn host_port(raw: u32) -> u16 {
    u16::from_be(raw as u16)
}

fn tcp_state(raw: u32) -> TcpState {
    match raw {
        1 => TcpState::Closed,
        2 => TcpState::Listen,
        3 => TcpState::SynSent,
        4 => TcpState::SynReceived,
        5 => TcpState::Established,
        6 => TcpState::FinWait1,
        7 => TcpState::FinWait2,
        8 => TcpState::CloseWait,
        9 => TcpState::Closing,
        10 => TcpState::LastAck,
        11 => TcpState::TimeWait,
        12 => TcpState::DeleteTcb,
        other => TcpState::Unknown(other),
    }
}

pub fn route_to(adapter: &NetworkAdapter, destination: NetworkAddress) -> Result<Route, String> {
    if adapter.status != InterfaceStatus::Up {
        return Err("The selected adapter is not currently up.".into());
    }
    let destination_address = sockaddr_inet(destination);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    let interface_luid = luid_from_adapter_id(&adapter.id)
        .ok_or_else(|| "Selected adapter identity is invalid.".to_string())?;
    // SAFETY: all inputs and outputs are valid, initialized sockaddr/route
    // structures. The LUID was revalidated from the current adapter snapshot.
    let result = unsafe {
        GetBestRoute2(
            &interface_luid,
            0,
            ptr::null(),
            &destination_address,
            0,
            &mut route,
            &mut source,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(format!("GetBestRoute2 failed with Windows error {result}."));
    }
    if route.InterfaceIndex != adapter.interface_index {
        return Err("Windows route resolution selected a different interface.".into());
    }
    let source = sockaddr_address(&source)
        .ok_or_else(|| "Windows did not return a usable route source address.".to_string())?;
    let gateway = sockaddr_gateway(&route.NextHop);
    Ok(Route {
        destination,
        interface_id: adapter.id.clone(),
        interface_index: route.InterfaceIndex,
        source,
        gateway,
    })
}

fn luid_from_adapter_id(
    id: &str,
) -> Option<windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH> {
    let value = u64::from_str_radix(id.strip_prefix("luid-")?, 16).ok()?;
    Some(windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH { Value: value })
}

fn sockaddr_inet(address: NetworkAddress) -> SOCKADDR_INET {
    let mut sockaddr = SOCKADDR_INET::default();
    match address.ip {
        IpAddr::V4(ip) => {
            let ipv4 = windows_sys::Win32::Networking::WinSock::SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: windows_sys::Win32::Networking::WinSock::IN_ADDR {
                    S_un: windows_sys::Win32::Networking::WinSock::IN_ADDR_0 {
                        S_addr: u32::from_ne_bytes(ip.octets()),
                    },
                },
                ..Default::default()
            };
            sockaddr.Ipv4 = ipv4;
        }
        IpAddr::V6(ip) => {
            let ipv6 = SOCKADDR_IN6 {
                sin6_family: AF_INET6,
                sin6_addr: IN6_ADDR {
                    u: IN6_ADDR_0 { Byte: ip.octets() },
                },
                Anonymous: windows_sys::Win32::Networking::WinSock::SOCKADDR_IN6_0 {
                    sin6_scope_id: address.scope_id,
                },
                ..Default::default()
            };
            sockaddr.Ipv6 = ipv6;
        }
    }
    sockaddr
}

fn sockaddr_address(address: &SOCKADDR_INET) -> Option<NetworkAddress> {
    // SAFETY: every SOCKADDR_INET passed here was zero-initialized or filled
    // by a Windows API, and family selects the active union member.
    match unsafe { address.si_family } {
        AF_INET => {
            // SAFETY: AF_INET selects the initialized Ipv4 union member.
            let ipv4 = unsafe { address.Ipv4 };
            // SAFETY: ipv4 came from the active SOCKADDR_INET member and its
            // S_addr field is the initialized IPv4 representation.
            let octets = unsafe { ipv4.sin_addr.S_un.S_addr.to_ne_bytes() };
            Some(NetworkAddress::new(IpAddr::V4(Ipv4Addr::from(octets))))
        }
        AF_INET6 => {
            // SAFETY: AF_INET6 selects the initialized Ipv6 union member.
            let ipv6 = unsafe { address.Ipv6 };
            // SAFETY: ipv6 came from the active SOCKADDR_INET member and its
            // 16-byte address and scope fields were initialized together.
            let octets = unsafe { ipv6.sin6_addr.u.Byte };
            // SAFETY: the SOCKADDR_IN6 scope-id union member was initialized
            // when the address was constructed or returned by Windows.
            let scope_id = unsafe { ipv6.Anonymous.sin6_scope_id };
            Some(NetworkAddress {
                ip: IpAddr::V6(Ipv6Addr::from(octets)),
                scope_id,
            })
        }
        _ => None,
    }
}

fn sockaddr_gateway(address: &SOCKADDR_INET) -> Option<NetworkAddress> {
    sockaddr_address(address).filter(|address| !address.ip.is_unspecified())
}

pub fn probe_icmp(route: &Route, timeout_ms: u32) -> ProbeOutcome {
    let timeout_ms = timeout_ms.clamp(1, MAX_PROBE_TIMEOUT_MS);
    match (
        system_route_matches(route),
        route.source.ip,
        route.destination.ip,
    ) {
        (Ok(true), IpAddr::V4(_), IpAddr::V4(destination)) => probe_ipv4(destination, timeout_ms),
        (Ok(true), IpAddr::V6(_), IpAddr::V6(_)) => probe_ipv6(route, timeout_ms),
        (Ok(false), _, _) => ProbeOutcome::error(
            "The operating-system route differs from the selected adapter; no probe was sent.",
            None,
        ),
        (Err(reason), _, _) => ProbeOutcome::error(reason, None),
        _ => ProbeOutcome::error(
            "Route source and destination IP families do not match.",
            None,
        ),
    }
}

fn system_route_matches(route: &Route) -> Result<bool, String> {
    let destination = sockaddr_inet(route.destination);
    let mut best_route = MIB_IPFORWARD_ROW2::default();
    let mut best_source = SOCKADDR_INET::default();
    // SAFETY: all outputs point to initialized writable locals, destination is
    // a valid sockaddr, and null LUID/index asks Windows for its actual route.
    let result = unsafe {
        GetBestRoute2(
            ptr::null(),
            0,
            ptr::null(),
            &destination,
            0,
            &mut best_route,
            &mut best_source,
        )
    };
    if result != ERROR_SUCCESS {
        return Err(format!(
            "GetBestRoute2 could not verify the operating-system route (Windows error {result})."
        ));
    }
    let source = sockaddr_address(&best_source).ok_or_else(|| {
        "Windows did not return a usable operating-system route source address.".to_string()
    })?;
    Ok(best_route.InterfaceIndex == route.interface_index
        && source == route.source
        && sockaddr_gateway(&best_route.NextHop) == route.gateway)
}

fn probe_ipv4(destination: Ipv4Addr, timeout_ms: u32) -> ProbeOutcome {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2,
    };
    // SAFETY: IcmpCreateFile has no input pointers and returns an owned handle.
    let handle = unsafe { IcmpCreateFile() };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return api_error("Could not create a Windows ICMPv4 handle.");
    }
    struct IcmpHandle(HANDLE);
    impl Drop for IcmpHandle {
        fn drop(&mut self) {
            // SAFETY: handle was returned by IcmpCreateFile and is closed once.
            unsafe { IcmpCloseHandle(self.0) };
        }
    }
    let _handle = IcmpHandle(handle);
    let mut reply = [0_u64; MAX_PROBE_REPLY_BYTES.div_ceil(size_of::<u64>())];
    // SAFETY: request data is null with length zero; reply is an aligned,
    // writable buffer; target is encoded in network byte order and the
    // current route was checked against the selected adapter immediately
    // before this call; the timeout is capped at one second.
    let count = unsafe {
        IcmpSendEcho2(
            handle,
            ptr::null_mut(),
            None,
            ptr::null(),
            u32::from_ne_bytes(destination.octets()),
            ptr::null(),
            0,
            ptr::null(),
            reply.as_mut_ptr().cast(),
            u32::try_from(reply.len() * size_of::<u64>()).unwrap_or(u32::MAX),
            timeout_ms,
        )
    };
    if count == 0 {
        // SAFETY: GetLastError reads the calling thread's most recent Win32 status.
        let error = unsafe { GetLastError() };
        return if error == ERROR_TIMEOUT {
            ProbeOutcome::timeout()
        } else {
            api_error_with_code("IcmpSendEcho2 did not return a reply.", error)
        };
    }
    // SAFETY: a successful reply count means the API initialized the first
    // ICMP_ECHO_REPLY structure in the supplied aligned buffer.
    let response = unsafe { ptr::read_unaligned(reply.as_ptr().cast::<ICMP_ECHO_REPLY>()) };
    outcome_from_icmp_status(response.Status, f64::from(response.RoundTripTime))
}

fn probe_ipv6(route: &Route, timeout_ms: u32) -> ProbeOutcome {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle,
    };
    let (IpAddr::V6(source), IpAddr::V6(destination)) = (route.source.ip, route.destination.ip)
    else {
        return ProbeOutcome::error("IPv6 route addresses are inconsistent.", None);
    };
    // SAFETY: Icmp6CreateFile has no input pointers and returns an owned handle.
    let handle = unsafe { Icmp6CreateFile() };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return api_error("Could not create a Windows ICMPv6 handle.");
    }
    struct IcmpHandle(HANDLE);
    impl Drop for IcmpHandle {
        fn drop(&mut self) {
            // SAFETY: handle was returned by Icmp6CreateFile and is closed once.
            unsafe { IcmpCloseHandle(self.0) };
        }
    }
    let _handle = IcmpHandle(handle);
    let source = sockaddr_in6(source, route.source.scope_id);
    let destination = sockaddr_in6(destination, route.destination.scope_id);
    let mut reply = [0_u64; MAX_PROBE_REPLY_BYTES.div_ceil(size_of::<u64>())];
    // SAFETY: source/destination and reply storage are initialized and live;
    // request data is null with zero length and timeout is capped to 1s.
    let count = unsafe {
        Icmp6SendEcho2(
            handle,
            ptr::null_mut(),
            None,
            ptr::null(),
            &source,
            &destination,
            ptr::null(),
            0,
            ptr::null(),
            reply.as_mut_ptr().cast(),
            u32::try_from(reply.len() * size_of::<u64>()).unwrap_or(u32::MAX),
            timeout_ms,
        )
    };
    if count == 0 {
        // SAFETY: GetLastError reads the calling thread's most recent Win32 status.
        let error = unsafe { GetLastError() };
        return if error == ERROR_TIMEOUT {
            ProbeOutcome::timeout()
        } else {
            api_error_with_code("Icmp6SendEcho2 did not return a reply.", error)
        };
    }
    // SAFETY: a successful reply count means the API initialized the first
    // ICMPV6_ECHO_REPLY_LH structure in the supplied aligned buffer.
    let response = unsafe { ptr::read_unaligned(reply.as_ptr().cast::<ICMPV6_ECHO_REPLY_LH>()) };
    outcome_from_icmp_status(response.Status, f64::from(response.RoundTripTime))
}

fn sockaddr_in6(address: Ipv6Addr, scope_id: u32) -> SOCKADDR_IN6 {
    SOCKADDR_IN6 {
        sin6_family: AF_INET6,
        sin6_port: 0,
        sin6_flowinfo: 0,
        sin6_addr: IN6_ADDR {
            u: IN6_ADDR_0 {
                Byte: address.octets(),
            },
        },
        Anonymous: windows_sys::Win32::Networking::WinSock::SOCKADDR_IN6_0 {
            sin6_scope_id: scope_id,
        },
    }
}

fn outcome_from_icmp_status(status: u32, rtt_ms: f64) -> ProbeOutcome {
    if status == IP_SUCCESS {
        return ProbeOutcome::reply(rtt_ms);
    }
    if status == IP_REQ_TIMED_OUT {
        return ProbeOutcome::timeout();
    }
    if matches!(
        status,
        IP_DEST_NET_UNREACHABLE
            | IP_DEST_HOST_UNREACHABLE
            | IP_DEST_PORT_UNREACHABLE
            | IP_DEST_PROT_UNREACHABLE
            | IP_TTL_EXPIRED_TRANSIT
    ) {
        return ProbeOutcome {
            kind: ProbeOutcomeKind::Unreachable,
            round_trip_ms: None,
            system_code: Some(status),
            reason: Some(
                "The ICMP response reported that the destination could not be reached.".into(),
            ),
        };
    }
    ProbeOutcome {
        kind: ProbeOutcomeKind::Unreachable,
        round_trip_ms: None,
        system_code: Some(status),
        reason: Some("An ICMP response was received without a successful echo reply.".into()),
    }
}

fn api_error(reason: &str) -> ProbeOutcome {
    // SAFETY: GetLastError reads the calling thread's most recent Win32 status.
    api_error_with_code(reason, unsafe { GetLastError() })
}

fn api_error_with_code(reason: &str, code: u32) -> ProbeOutcome {
    ProbeOutcome::error(format!("{reason} Windows error {code}."), Some(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_endpoint_values_decode_byte_order_and_tcp_state() {
        assert_eq!(ipv4_from_windows(0x0403_0201), Ipv4Addr::new(1, 2, 3, 4));
        assert_eq!(host_port(0x0000_5000), 80);
        assert_eq!(tcp_state(5), TcpState::Established);
        assert_eq!(tcp_state(2), TcpState::Listen);
        assert_eq!(tcp_state(90), TcpState::Unknown(90));
    }

    #[test]
    fn icmp_api_statuses_keep_timeout_unreachable_and_reply_distinct() {
        assert_eq!(
            outcome_from_icmp_status(IP_SUCCESS, 8.0).kind,
            ProbeOutcomeKind::Reply
        );
        assert_eq!(
            outcome_from_icmp_status(IP_REQ_TIMED_OUT, 0.0).kind,
            ProbeOutcomeKind::Timeout
        );
        assert_eq!(
            outcome_from_icmp_status(IP_DEST_HOST_UNREACHABLE, 0.0).kind,
            ProbeOutcomeKind::Unreachable
        );
    }
}
