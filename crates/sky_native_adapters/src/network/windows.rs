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
    ERROR_SUCCESS, FILETIME, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, STILL_ACTIVE,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, GetExtendedTcpTable, GetExtendedUdpTable,
    GetIfEntry2, IP_ADAPTER_ADDRESSES_LH, IP_ADAPTER_GATEWAY_ADDRESS_LH,
    IP_ADAPTER_UNICAST_ADDRESS_LH, MIB_IF_ROW2, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID, TCP_TABLE_OWNER_PID_ALL, UDP_TABLE_OWNER_PID,
};
use windows_sys::Win32::NetworkManagement::Ndis::NET_IF_OPER_STATUS_UP;
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN6};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::System::WindowsProgramming::QueryUnbiasedInterruptTime;
use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};

mod icmp;
mod routes;
pub use icmp::probe_icmp;
pub use routes::route_to;

const INITIAL_ADAPTER_BUFFER_BYTES: usize = 16 * 1024;
const MAX_ADAPTER_BUFFER_BYTES: usize = 1024 * 1024;
const MAX_BUFFER_RETRIES: usize = 4;
const MAX_ADDRESS_NODES: usize = 256;
const MAX_NAME_UNITS: usize = 256;
const MAX_PROCESS_IMAGE_UNITS: usize = 32_768;
const MAX_PROBE_REPLY_BYTES: usize = 256;
const MAX_PROBE_TIMEOUT_MS: u32 = super::MAX_PROBE_TIMEOUT_MS;

fn combine_reasons(first: Option<String>, second: Option<String>) -> Option<String> {
    match (first, second) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (Some(reason), None) | (None, Some(reason)) => Some(reason),
        (None, None) => None,
    }
}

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
        Ok((mut adapters, truncated, reason)) => {
            let (default_routes, route_reason) = routes::collect_default_routes();
            for (interface_luid, gateway) in default_routes {
                let id = format!("luid-{interface_luid:016x}");
                if let Some(adapter) = adapters.iter_mut().find(|adapter| adapter.id == id) {
                    adapter.default_gateways.push(gateway);
                }
            }
            for adapter in &mut adapters {
                adapter.default_gateways.sort_unstable();
                adapter.default_gateways.dedup();
            }
            AdapterSnapshot {
                status: CollectionStatus::Available,
                adapters,
                truncated,
                reason: combine_reasons(reason, route_reason),
            }
        }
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
        // SAFETY: GetAdaptersAddresses initialized the IPv6 interface index
        // for this adapter node independently from the IPv4 index above.
        let ipv6_interface_index = row.Ipv6IfIndex;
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
            ipv6_interface_index,
            name,
            status,
            link_speed_bps,
            addresses,
            gateways,
            default_gateways: Vec::new(),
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
            Some(NetworkAddress::with_scope(
                IpAddr::V6(Ipv6Addr::from(octets)),
                scope_id,
            ))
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
            "No top-level window process was observed; process attribution was not observed in this sample."
                .into(),
        );
    }

    let mut verified = Vec::new();
    let mut unavailable_candidates = 0;
    let mut denied_candidates = 0;
    for pid in window_ids.pids {
        match query_process_identity(pid) {
            Ok(Some(identity)) => verified.push(identity),
            Ok(None) => {}
            Err(ProcessQueryError::AccessDenied) => denied_candidates += 1,
            Err(ProcessQueryError::Unavailable) => unavailable_candidates += 1,
        }
    }
    verified.sort_by_key(|process| (process.pid, process.creation_time_filetime));
    verified.dedup_by_key(|process| (process.pid, process.creation_time_filetime));
    let candidate_status =
        classify_process_candidates(verified.len(), unavailable_candidates, denied_candidates);
    if verified.is_empty() {
        if candidate_status == EndpointStatus::PermissionDenied {
            return empty_endpoints(
                EndpointStatus::PermissionDenied,
                "Some window process identities were inaccessible; no Sky.exe process candidate could be attributed.".into(),
            );
        }
        if candidate_status == EndpointStatus::Unverified {
            return empty_endpoints(
                EndpointStatus::Unverified,
                "Some window process identities changed or exited during inspection; no Sky.exe process candidate could be attributed.".into(),
            );
        }
        return empty_endpoints(
            EndpointStatus::NotObserved,
            "No windowed process with the verified executable basename Sky.exe was observed."
                .into(),
        );
    }
    if candidate_status == EndpointStatus::Ambiguous {
        return EndpointSnapshot {
            status: EndpointStatus::Ambiguous,
            processes: Vec::new(),
            tcp: Vec::new(),
            udp: Vec::new(),
            truncated: false,
            reason: Some("More than one Sky.exe process identity was observed; endpoint attribution is withheld.".into()),
        };
    }
    let process = verified.pop().expect("exactly one process was verified");
    collect_process_endpoints(
        process,
        candidate_status,
        denied_candidates,
        unavailable_candidates,
    )
}

fn collect_process_endpoints(
    process: SkyProcessIdentity,
    candidate_status: EndpointStatus,
    denied_candidates: usize,
    unavailable_candidates: usize,
) -> EndpointSnapshot {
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
    cap_endpoint_rows(&mut tcp, &mut udp, &mut truncated);
    let partial_reason = (candidate_status == EndpointStatus::Partial).then(|| {
        match (denied_candidates > 0, unavailable_candidates > 0) {
            (true, true) => "Some window process candidates were inaccessible, exited, or changed during identity checks; rows are attributed only to the identity that was verified.".to_owned(),
            (true, false) => "Some window process candidates were inaccessible; rows are attributed only to the identity that was verified.".to_owned(),
            (false, true) => "Some window process candidates exited or changed during identity checks; rows are attributed only to the identity that was verified.".to_owned(),
            (false, false) => "Some window process candidates were not fully attributed; rows are limited to the verified identity.".to_owned(),
        }
    });
    let truncated_reason =
        truncated.then(|| "Endpoint list was capped at 128 rows total.".to_owned());
    EndpointSnapshot {
        status: candidate_status,
        processes: vec![process],
        tcp,
        udp,
        truncated,
        reason: truncated_reason.or(partial_reason),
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
    query_process_identity_with_basename(pid, "Sky.exe")
}

fn query_process_identity_with_basename(
    pid: u32,
    expected_basename: &str,
) -> Result<Option<SkyProcessIdentity>, ProcessQueryError> {
    let handle = open_process(pid)?;
    let Some((path, creation_time_filetime)) = process_details(handle.0) else {
        return Err(ProcessQueryError::Unavailable);
    };
    let basename = path.rsplit(['\\', '/']).next().unwrap_or_default();
    if !basename.eq_ignore_ascii_case(expected_basename) {
        return Ok(None);
    }
    if !process_is_live(handle.0) {
        return Err(ProcessQueryError::Unavailable);
    }
    Ok(Some(SkyProcessIdentity {
        pid,
        creation_time_filetime,
        executable_name: expected_basename.into(),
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
                .is_some_and(|name| name.eq_ignore_ascii_case(&expected.executable_name))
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
            local_address: NetworkAddress::with_scope(
                IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                owner_scope_id(row.dwLocalScopeId),
            ),
            local_port: host_port(row.dwLocalPort),
            remote_address: (!remote.is_unspecified() && remote_port != 0).then_some(
                NetworkAddress::with_scope(IpAddr::V6(remote), owner_scope_id(row.dwRemoteScopeId)),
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
            local_address: NetworkAddress::with_scope(
                IpAddr::V6(Ipv6Addr::from(row.ucLocalAddr)),
                owner_scope_id(row.dwLocalScopeId),
            ),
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

fn owner_scope_id(raw_network_order: u32) -> u32 {
    u32::from_be(raw_network_order)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{SocketAddrV4, TcpListener, TcpStream, UdpSocket};
    use std::thread;
    use std::time::Duration;
    use windows_sys::Win32::Foundation::ERROR_NOT_FOUND;
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetPerTcp6ConnectionEStats, GetPerTcpConnectionEStats, MIB_TCP_STATE_ESTAB, MIB_TCP6ROW,
        MIB_TCPROW_LH, MIB_TCPROW_LH_0, TCP_ESTATS_PATH_ROD_v0, TCP_ESTATS_PATH_RW_v0,
        TcpConnectionEstatsPath,
    };
    use windows_sys::Win32::Networking::WinSock::{IN6_ADDR, IN6_ADDR_0};

    fn current_test_process_identity() -> SkyProcessIdentity {
        let process_name = std::env::current_exe()
            .expect("test executable path")
            .file_name()
            .expect("test executable basename")
            .to_string_lossy()
            .into_owned();
        query_process_identity_with_basename(std::process::id(), &process_name)
            .expect("current test process can be queried")
            .expect("current executable basename matches")
    }

    #[test]
    fn windows_endpoint_values_decode_byte_order_and_tcp_state() {
        assert_eq!(ipv4_from_windows(0x0403_0201), Ipv4Addr::new(1, 2, 3, 4));
        assert_eq!(host_port(0x0000_5000), 80);
        assert_eq!(owner_scope_id(3_u32.to_be()), 3);
        assert_eq!(tcp_state(5), TcpState::Established);
        assert_eq!(tcp_state(2), TcpState::Listen);
        assert_eq!(tcp_state(90), TcpState::Unknown(90));
    }

    #[test]
    fn process_incarnation_revalidation_rejects_pid_reuse_without_attributing_rows() {
        let actual = current_test_process_identity();
        assert!(
            query_process_identity_with_basename(std::process::id(), "unrelated.exe")
                .unwrap()
                .is_none()
        );
        let reused_pid = SkyProcessIdentity {
            creation_time_filetime: actual.creation_time_filetime.saturating_add(1),
            ..actual
        };
        let snapshot = collect_process_endpoints(reused_pid, EndpointStatus::Observed, 0, 0);
        assert_eq!(snapshot.status, EndpointStatus::Unverified);
        assert!(snapshot.processes.is_empty());
        assert!(snapshot.tcp.is_empty());
        assert!(snapshot.udp.is_empty());
    }

    #[test]
    fn production_owner_tables_attribute_owned_loopback_peers() {
        let identity = current_test_process_identity();

        let listener4 = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("IPv4 loopback bind");
        let mut stream4 =
            TcpStream::connect(listener4.local_addr().unwrap()).expect("IPv4 connect");
        let accepted4 = listener4.accept().expect("IPv4 accept").0;
        let udp4 = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("IPv4 UDP loopback bind");
        udp4.set_read_timeout(Some(Duration::from_secs(1)))
            .expect("bound IPv4 UDP peer accepts a bounded read");
        let udp4_sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("IPv4 UDP peer");
        udp4_sender
            .send_to(&[0x5a], udp4.local_addr().unwrap())
            .expect("send owned IPv4 UDP datagram");
        let mut udp_buffer = [0_u8; 1];
        udp4.recv_from(&mut udp_buffer)
            .expect("receive owned IPv4 UDP datagram");
        stream4
            .write_all(&[0x5a])
            .expect("send owned IPv4 TCP byte");
        accepted4
            .try_clone()
            .unwrap()
            .read_exact(&mut udp_buffer)
            .expect("receive owned IPv4 TCP byte");
        let stats4 = read_path_estats_v4(&stream4);
        report_path_estats("IPv4", stats4);

        let listener6 = match TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
            Ok(listener) => {
                let mut stream = TcpStream::connect(listener.local_addr().unwrap())
                    .expect("IPv6 loopback connect");
                let accepted = listener.accept().expect("IPv6 loopback accept").0;
                stream.write_all(&[0x5a]).expect("send owned IPv6 TCP byte");
                accepted
                    .try_clone()
                    .unwrap()
                    .read_exact(&mut udp_buffer)
                    .expect("receive owned IPv6 TCP byte");
                let stats = read_path_estats_v6(&stream);
                report_path_estats("IPv6", stats);
                Some((listener, stream, accepted))
            }
            Err(error) => {
                eprintln!("SKIPPED IPv6 TCP loopback check: {error}");
                None
            }
        };
        let udp6 = match UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)) {
            Ok(socket) => {
                socket
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .expect("bound IPv6 UDP peer accepts a bounded read");
                let sender =
                    UdpSocket::bind((Ipv6Addr::LOCALHOST, 0)).expect("IPv6 UDP sender bind");
                sender
                    .send_to(&[0x5a], socket.local_addr().unwrap())
                    .expect("send owned IPv6 UDP datagram");
                socket
                    .recv_from(&mut udp_buffer)
                    .expect("receive owned IPv6 UDP datagram");
                Some((socket, sender))
            }
            Err(error) => {
                eprintln!("SKIPPED IPv6 UDP loopback check: {error}");
                None
            }
        };

        let snapshot = (0..20)
            .find_map(|_| {
                let snapshot =
                    collect_process_endpoints(identity.clone(), EndpointStatus::Observed, 0, 0);
                let tcp4_seen = snapshot.tcp.iter().any(|row| {
                    row.process.pid == identity.pid
                        && row.local_address.ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
                        && row.local_port == listener4.local_addr().unwrap().port()
                });
                let udp4_seen = snapshot.udp.iter().any(|row| {
                    row.process.pid == identity.pid
                        && row.local_address.ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
                        && row.local_port == udp4.local_addr().unwrap().port()
                });
                let tcp6_seen = listener6.as_ref().is_none_or(|(listener, _, _)| {
                    let port = listener.local_addr().unwrap().port();
                    snapshot.tcp.iter().any(|row| {
                        row.process.pid == identity.pid
                            && row.local_address.ip == IpAddr::V6(Ipv6Addr::LOCALHOST)
                            && row.local_port == port
                    })
                });
                let udp6_seen = udp6.as_ref().is_none_or(|(socket, _sender)| {
                    let port = socket.local_addr().unwrap().port();
                    snapshot.udp.iter().any(|row| {
                        row.process.pid == identity.pid
                            && row.local_address.ip == IpAddr::V6(Ipv6Addr::LOCALHOST)
                            && row.local_port == port
                    })
                });
                (tcp4_seen && udp4_seen && tcp6_seen && udp6_seen)
                    .then_some(snapshot)
                    .or_else(|| {
                        thread::sleep(Duration::from_millis(25));
                        None
                    })
            })
            .expect("production owner tables observe the test-owned IPv4 peers");

        assert!(snapshot.tcp.iter().any(|row| {
            row.process.pid == identity.pid
                && row.local_address.ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
                && row.local_port == listener4.local_addr().unwrap().port()
                && matches!(row.state, TcpState::Listen | TcpState::Established)
        }));
        assert!(snapshot.udp.iter().any(|row| {
            row.process.pid == identity.pid
                && row.local_address.ip == IpAddr::V4(Ipv4Addr::LOCALHOST)
                && row.local_port == udp4.local_addr().unwrap().port()
        }));
        if let Some((listener, _stream, _accepted)) = &listener6 {
            let port = listener.local_addr().unwrap().port();
            assert!(snapshot.tcp.iter().any(|row| {
                row.process.pid == identity.pid
                    && row.local_address.ip == IpAddr::V6(Ipv6Addr::LOCALHOST)
                    && row.local_port == port
            }));
        }
        if let Some((socket, _sender)) = &udp6 {
            let port = socket.local_addr().unwrap().port();
            assert!(snapshot.udp.iter().any(|row| {
                row.process.pid == identity.pid
                    && row.local_address.ip == IpAddr::V6(Ipv6Addr::LOCALHOST)
                    && row.local_port == port
            }));
        }

        drop((
            stream4,
            accepted4,
            listener4,
            udp4,
            udp4_sender,
            listener6,
            udp6,
        ));
    }

    #[test]
    #[ignore = "run only after explicit local Sky observation authorization and with SKY_NETWORK_QUALIFICATION_LIVE_SKY=1"]
    fn explicitly_authorized_live_sky_endpoint_qualification() {
        assert_eq!(
            std::env::var("SKY_NETWORK_QUALIFICATION_LIVE_SKY").as_deref(),
            Ok("1"),
            "live Sky qualification requires explicit environment opt-in"
        );

        let mut previous_tuples: Option<(Vec<TcpConnection>, Vec<UdpBinding>)> = None;
        let mut previous_identity: Option<(u32, u64)> = None;
        let mut changed_samples = 0;
        for sample_index in 0..5 {
            let snapshot = collect_sky_endpoints();
            assert!(
                matches!(
                    snapshot.status,
                    EndpointStatus::Observed | EndpointStatus::Partial
                ),
                "Sky.exe was not safely attributed: {:?}",
                snapshot.status
            );
            assert_eq!(snapshot.processes.len(), 1);
            let process = &snapshot.processes[0];
            let identity = (process.pid, process.creation_time_filetime);
            let mut tcp = snapshot.tcp.clone();
            tcp.sort_by_key(|row| {
                (
                    row.local_address,
                    row.local_port,
                    row.remote_address,
                    row.remote_port,
                )
            });
            let mut udp = snapshot.udp.clone();
            udp.sort_by_key(|row| (row.local_address, row.local_port));
            let tuples = (tcp, udp);
            let tuple_changed = previous_tuples
                .as_ref()
                .is_some_and(|previous| previous.0 != tuples.0 || previous.1 != tuples.1);
            if tuple_changed {
                changed_samples += 1;
            }
            if let Some(previous) = previous_identity {
                assert_eq!(identity, previous, "Sky.exe process incarnation changed");
            }
            previous_identity = Some(identity);
            previous_tuples = Some(tuples);
            println!(
                "LIVE-SKY-QUAL sample={} status={:?} processes={} tcp_remote_rows={} udp_local_bind_rows={} tuple_changed={}",
                sample_index + 1,
                snapshot.status,
                snapshot.processes.len(),
                snapshot.tcp.len(),
                snapshot.udp.len(),
                tuple_changed
            );
            if sample_index < 4 {
                thread::sleep(Duration::from_secs(1));
            }
        }
        println!("LIVE-SKY-QUAL total_tuple_changes={changed_samples}");
    }

    #[derive(Clone, Copy, Debug)]
    struct PathEstatsSample {
        sample_rtt_ms: u32,
        smoothed_rtt_ms: u32,
        rtt_variation_ms: u32,
        retransmitted_segments: u32,
    }

    fn report_path_estats(family: &str, sample: Result<Option<PathEstatsSample>, u32>) {
        match sample {
            Ok(Some(stats)) => println!(
                "OWNED-PEER TCP/{family}: read-only EStats enabled; sample_rtt_ms={} smoothed_rtt_ms={} rtt_variation_ms={} retransmitted_segments={}",
                stats.sample_rtt_ms,
                stats.smoothed_rtt_ms,
                stats.rtt_variation_ms,
                stats.retransmitted_segments
            ),
            Ok(None) => println!(
                "OWNED-PEER TCP/{family}: path EStats collection disabled; RTT and retransmission fields unavailable without enabling collection"
            ),
            Err(code) => println!(
                "OWNED-PEER TCP/{family}: read-only path EStats unavailable; Windows error {code}"
            ),
        }
    }

    fn read_path_estats_v4(stream: &TcpStream) -> Result<Option<PathEstatsSample>, u32> {
        let local = match stream.local_addr().map_err(|_| ERROR_NOT_FOUND)? {
            std::net::SocketAddr::V4(address) => address,
            std::net::SocketAddr::V6(_) => return Err(ERROR_NOT_FOUND),
        };
        let remote = match stream.peer_addr().map_err(|_| ERROR_NOT_FOUND)? {
            std::net::SocketAddr::V4(address) => address,
            std::net::SocketAddr::V6(_) => return Err(ERROR_NOT_FOUND),
        };
        let row = tcp_row_v4(local, remote);
        let mut rw = TCP_ESTATS_PATH_RW_v0::default();
        // SAFETY: the row contains the live owned peer tuple and the writable
        // Rw buffer has the SDK-defined version-zero size. No Set API is used.
        let status = unsafe {
            GetPerTcpConnectionEStats(
                &row,
                TcpConnectionEstatsPath,
                (&mut rw as *mut TCP_ESTATS_PATH_RW_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_RW_v0>() as u32,
                ptr::null_mut(),
                0,
                0,
                ptr::null_mut(),
                0,
                0,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        if !rw.EnableCollection {
            return Ok(None);
        }
        read_path_rod_v4(&row, rw)
    }

    fn read_path_rod_v4(
        row: &MIB_TCPROW_LH,
        mut rw: TCP_ESTATS_PATH_RW_v0,
    ) -> Result<Option<PathEstatsSample>, u32> {
        let mut rod = TCP_ESTATS_PATH_ROD_v0::default();
        // SAFETY: version-zero buffers match the Windows SDK structures. This
        // read occurs only after Windows reported EnableCollection as true.
        let status = unsafe {
            GetPerTcpConnectionEStats(
                row,
                TcpConnectionEstatsPath,
                (&mut rw as *mut TCP_ESTATS_PATH_RW_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_RW_v0>() as u32,
                ptr::null_mut(),
                0,
                0,
                (&mut rod as *mut TCP_ESTATS_PATH_ROD_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_ROD_v0>() as u32,
            )
        };
        (status == ERROR_SUCCESS)
            .then_some(PathEstatsSample {
                sample_rtt_ms: rod.SampleRtt,
                smoothed_rtt_ms: rod.SmoothedRtt,
                rtt_variation_ms: rod.RttVar,
                retransmitted_segments: rod.PktsRetrans,
            })
            .map(Some)
            .ok_or(status)
    }

    fn read_path_estats_v6(stream: &TcpStream) -> Result<Option<PathEstatsSample>, u32> {
        let local = match stream.local_addr().map_err(|_| ERROR_NOT_FOUND)? {
            std::net::SocketAddr::V6(address) => address,
            std::net::SocketAddr::V4(_) => return Err(ERROR_NOT_FOUND),
        };
        let remote = match stream.peer_addr().map_err(|_| ERROR_NOT_FOUND)? {
            std::net::SocketAddr::V6(address) => address,
            std::net::SocketAddr::V4(_) => return Err(ERROR_NOT_FOUND),
        };
        let row = tcp_row_v6(local, remote);
        let mut rw = TCP_ESTATS_PATH_RW_v0::default();
        // SAFETY: the row contains the live owned IPv6 peer tuple and the
        // writable Rw buffer has the SDK-defined version-zero size.
        let status = unsafe {
            GetPerTcp6ConnectionEStats(
                &row,
                TcpConnectionEstatsPath,
                (&mut rw as *mut TCP_ESTATS_PATH_RW_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_RW_v0>() as u32,
                ptr::null_mut(),
                0,
                0,
                ptr::null_mut(),
                0,
                0,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        if !rw.EnableCollection {
            return Ok(None);
        }

        let mut rod = TCP_ESTATS_PATH_ROD_v0::default();
        // SAFETY: version-zero buffers match the Windows SDK structures. This
        // read occurs only after Windows reported EnableCollection as true.
        let status = unsafe {
            GetPerTcp6ConnectionEStats(
                &row,
                TcpConnectionEstatsPath,
                (&mut rw as *mut TCP_ESTATS_PATH_RW_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_RW_v0>() as u32,
                ptr::null_mut(),
                0,
                0,
                (&mut rod as *mut TCP_ESTATS_PATH_ROD_v0).cast(),
                0,
                size_of::<TCP_ESTATS_PATH_ROD_v0>() as u32,
            )
        };
        (status == ERROR_SUCCESS)
            .then_some(PathEstatsSample {
                sample_rtt_ms: rod.SampleRtt,
                smoothed_rtt_ms: rod.SmoothedRtt,
                rtt_variation_ms: rod.RttVar,
                retransmitted_segments: rod.PktsRetrans,
            })
            .map(Some)
            .ok_or(status)
    }

    fn tcp_row_v4(local: SocketAddrV4, remote: SocketAddrV4) -> MIB_TCPROW_LH {
        MIB_TCPROW_LH {
            Anonymous: MIB_TCPROW_LH_0 {
                dwState: MIB_TCP_STATE_ESTAB as u32,
            },
            dwLocalAddr: u32::from_ne_bytes(local.ip().octets()),
            dwLocalPort: u32::from(local.port().to_be()),
            dwRemoteAddr: u32::from_ne_bytes(remote.ip().octets()),
            dwRemotePort: u32::from(remote.port().to_be()),
        }
    }

    fn tcp_row_v6(local: std::net::SocketAddrV6, remote: std::net::SocketAddrV6) -> MIB_TCP6ROW {
        MIB_TCP6ROW {
            State: MIB_TCP_STATE_ESTAB,
            LocalAddr: IN6_ADDR {
                u: IN6_ADDR_0 {
                    Byte: local.ip().octets(),
                },
            },
            dwLocalScopeId: local.scope_id(),
            dwLocalPort: u32::from(local.port().to_be()),
            RemoteAddr: IN6_ADDR {
                u: IN6_ADDR_0 {
                    Byte: remote.ip().octets(),
                },
            },
            dwRemoteScopeId: remote.scope_id(),
            dwRemotePort: u32::from(remote.port().to_be()),
        }
    }

    #[test]
    #[ignore = "run only with SKY_NETWORK_QUALIFICATION_GATEWAY set to an explicitly authorized local default gateway"]
    fn explicitly_authorized_gateway_native_icmp_qualification() {
        let target_ip = std::env::var("SKY_NETWORK_QUALIFICATION_GATEWAY")
            .expect(
                "set SKY_NETWORK_QUALIFICATION_GATEWAY to an explicitly authorized local gateway",
            )
            .parse::<IpAddr>()
            .expect("qualification gateway must be an IPv4 or IPv6 literal");
        let target = NetworkAddress::new(target_ip);
        let adapters = collect_adapters();
        assert_eq!(adapters.status, CollectionStatus::Available);
        let adapter = adapters
            .adapters
            .iter()
            .find(|adapter| {
                adapter.status == InterfaceStatus::Up && adapter.default_gateways.contains(&target)
            })
            .expect("authorized target must be an OS-discovered default gateway");
        let route = route_to(adapter, target).expect("route to authorized default gateway");
        assert_eq!(route.destination, target);
        assert_eq!(route.source.ip.is_ipv4(), target_ip.is_ipv4());

        let mut records = Vec::new();
        for index in 0..5 {
            let result = probe_icmp(&route, 250);
            assert!(matches!(
                result.kind,
                ProbeOutcomeKind::Reply | ProbeOutcomeKind::Timeout | ProbeOutcomeKind::Unreachable
            ));
            records.push(ProbeRecord {
                elapsed_ms: index * 250,
                captured_at_ms: unix_epoch_ms_for_test(),
                outcome: result.kind,
                round_trip_ms: result.round_trip_ms,
            });
            thread::sleep(Duration::from_millis(50));
        }
        let stats = probe_statistics(&records, 1_000);
        println!(
            "GATEWAY-QUALIFICATION family={} replies={} timeouts={} unreachable={} errors={} rtt_observed={}",
            if target_ip.is_ipv4() { "IPv4" } else { "IPv6" },
            stats.successful_count,
            stats.timeout_count,
            stats.unreachable_count,
            stats.error_count,
            stats.latest_success_ms.is_some(),
        );
        assert_eq!(stats.error_count, 0);
        assert_eq!(
            stats.eligible_attempt_count,
            stats.successful_count + stats.timeout_count
        );
        assert_eq!(
            stats.successful_count + stats.timeout_count + stats.unreachable_count,
            5
        );
    }

    #[test]
    fn qualification_gateway_parameter_accepts_ip_literals_only() {
        assert_eq!(
            "192.0.2.1".parse::<IpAddr>().unwrap(),
            IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))
        );
        assert_eq!(
            "2001:db8::1".parse::<IpAddr>().unwrap(),
            IpAddr::V6("2001:db8::1".parse().unwrap())
        );
        assert!("gateway.example".parse::<IpAddr>().is_err());
    }

    fn unix_epoch_ms_for_test() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
            .try_into()
            .unwrap_or(u64::MAX)
    }
}
