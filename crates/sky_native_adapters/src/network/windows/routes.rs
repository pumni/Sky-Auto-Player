use crate::network::{
    AdapterSnapshot, EndpointRoute, EndpointRouteStatus, InterfaceStatus, NetworkAdapter,
    NetworkAddress, Route,
};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr};
use std::ptr;
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetBestRoute2, GetIpForwardTable2, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, AF_UNSPEC, IN_ADDR, IN_ADDR_0, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN,
    SOCKADDR_IN6, SOCKADDR_IN6_0, SOCKADDR_INET,
};

const MAX_ROUTE_TABLE_ENTRIES: u32 = 4096;

struct OwnedRouteTable(*mut MIB_IPFORWARD_TABLE2);

impl Drop for OwnedRouteTable {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: GetIpForwardTable2 allocated this table, and this owner
            // frees it exactly once after all row reads have completed.
            unsafe { FreeMibTable(self.0.cast::<c_void>()) };
        }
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
    let expected_index = if destination.ip.is_ipv4() {
        adapter.interface_index
    } else {
        adapter.ipv6_interface_index
    };
    if expected_index == 0 {
        return Err("Selected adapter has no interface index for this address family.".into());
    }
    // SAFETY: GetBestRoute2 initialized the route LUID on success, and the
    // selected LUID was constructed by luid_from_adapter_id.
    let selected_luid = unsafe { route.InterfaceLuid.Value };
    // SAFETY: luid_from_adapter_id initializes the NET_LUID union's Value.
    let expected_luid = unsafe { interface_luid.Value };
    if selected_luid != expected_luid || route.InterfaceIndex != expected_index {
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

pub fn route_to_destination(
    adapters: &AdapterSnapshot,
    source: NetworkAddress,
    destination: NetworkAddress,
) -> EndpointRoute {
    if source.ip.is_unspecified()
        || source.ip.is_multicast()
        || source.ip.is_ipv4() != destination.ip.is_ipv4()
        || destination.ip.is_unspecified()
        || destination.ip.is_multicast()
        || matches!(destination.ip, IpAddr::V4(address) if address.is_broadcast())
    {
        return EndpointRoute {
            status: EndpointRouteStatus::NotApplicable,
            interface_id: None,
            interface_name: None,
            interface_index: None,
            source_address: None,
            gateway_address: None,
            reason: Some(
                "The TCP row does not contain a usable unicast source and destination.".into(),
            ),
        };
    }
    let Some(adapter) = adapters.adapters.iter().find(|adapter| {
        adapter.status == InterfaceStatus::Up
            && adapter
                .addresses
                .iter()
                .any(|address| address.address == source)
    }) else {
        return EndpointRoute::unavailable(
            "The observed TCP source address is not assigned to a current active adapter.",
        );
    };
    let expected_index = if destination.ip.is_ipv4() {
        adapter.interface_index
    } else {
        adapter.ipv6_interface_index
    };
    if expected_index == 0 {
        return EndpointRoute::unavailable(
            "The observed TCP source adapter has no interface index for this address family.",
        );
    }
    if matches!(destination.ip, IpAddr::V6(address) if address.is_unicast_link_local())
        && destination.scope_id != 0
        && destination.scope_id != expected_index
    {
        return EndpointRoute::unavailable(
            "The observed TCP destination scope does not match its local source interface.",
        );
    }
    let Some(interface_luid) = luid_from_adapter_id(&adapter.id) else {
        return EndpointRoute::unavailable("The observed TCP source adapter identity is invalid.");
    };
    let destination_address = sockaddr_inet(destination);
    let source_address = sockaddr_inet(source);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut best_source = SOCKADDR_INET::default();
    // SAFETY: the active adapter LUID/index, observed local source, and
    // destination are initialized. The read-only query sends no traffic.
    let result = unsafe {
        GetBestRoute2(
            &interface_luid,
            expected_index,
            &source_address,
            &destination_address,
            0,
            &mut route,
            &mut best_source,
        )
    };
    if result != ERROR_SUCCESS {
        let status = match result {
            ERROR_NOT_FOUND => EndpointRouteStatus::NoRoute,
            ERROR_FILE_NOT_FOUND => EndpointRouteStatus::Unavailable,
            ERROR_ACCESS_DENIED => EndpointRouteStatus::PermissionDenied,
            _ => EndpointRouteStatus::Error,
        };
        return EndpointRoute {
            status,
            interface_id: None,
            interface_name: None,
            interface_index: None,
            source_address: None,
            gateway_address: None,
            reason: Some(format!("GetBestRoute2 returned Windows error {result}.")),
        };
    }

    let Some(best_source_address) = sockaddr_address(&best_source) else {
        return EndpointRoute {
            status: EndpointRouteStatus::Error,
            interface_id: None,
            interface_name: None,
            interface_index: Some(route.InterfaceIndex),
            source_address: None,
            gateway_address: None,
            reason: Some("Windows did not return a usable route source address.".into()),
        };
    };
    // SAFETY: GetBestRoute2 initialized the route LUID on success.
    let selected_luid = unsafe { route.InterfaceLuid.Value };
    // SAFETY: the LUID was constructed from the selected adapter's stable ID.
    let expected_luid = unsafe { interface_luid.Value };
    if selected_luid != expected_luid || route.InterfaceIndex != expected_index {
        return EndpointRoute::unavailable(
            "Windows route resolution selected a different interface than the observed source.",
        );
    }
    if best_source_address != source {
        return EndpointRoute::unavailable(
            "Windows did not preserve the observed TCP source address for this route prediction.",
        );
    }
    EndpointRoute {
        status: EndpointRouteStatus::Available,
        interface_id: Some(adapter.id.clone()),
        interface_name: Some(adapter.name.clone()),
        interface_index: Some(expected_index),
        source_address: Some(best_source_address),
        gateway_address: sockaddr_gateway(&route.NextHop),
        reason: None,
    }
}

pub(super) fn collect_default_routes() -> (Vec<(u64, NetworkAddress)>, Option<String>) {
    let mut table = ptr::null_mut();
    // SAFETY: `table` is a valid output pointer and AF_UNSPEC requests only
    // the local IPv4/IPv6 forwarding table. The table contains no traffic data.
    let result = unsafe { GetIpForwardTable2(AF_UNSPEC, &mut table) };
    if result == ERROR_NOT_FOUND {
        return (Vec::new(), None);
    }
    if result != ERROR_SUCCESS {
        return (
            Vec::new(),
            Some(format!(
                "GetIpForwardTable2 returned Windows error {result}."
            )),
        );
    }
    if table.is_null() {
        return (
            Vec::new(),
            Some("GetIpForwardTable2 succeeded without returning a route table.".into()),
        );
    }

    let table = OwnedRouteTable(table);
    // SAFETY: the non-null pointer is the table returned by GetIpForwardTable2.
    let count = unsafe { (*table.0).NumEntries };
    if count > MAX_ROUTE_TABLE_ENTRIES {
        return (
            Vec::new(),
            Some(format!(
                "Windows route table exceeded the {MAX_ROUTE_TABLE_ENTRIES}-row safety bound."
            )),
        );
    }
    // SAFETY: the API owns a table with `count` initialized rows. The field
    // address respects the SDK structure's alignment padding, and the row
    // count has been checked against the explicit processing bound.
    let rows = unsafe {
        std::slice::from_raw_parts(
            ptr::addr_of!((*table.0).Table).cast::<MIB_IPFORWARD_ROW2>(),
            count as usize,
        )
    };
    let mut routes = Vec::new();
    for row in rows {
        let Some(prefix) = sockaddr_address(&row.DestinationPrefix.Prefix) else {
            continue;
        };
        if row.DestinationPrefix.PrefixLength != 0 || !prefix.ip.is_unspecified() {
            continue;
        }
        let Some(gateway) = sockaddr_gateway(&row.NextHop) else {
            continue;
        };
        if gateway.ip.is_multicast() || gateway.ip.is_ipv4() != prefix.ip.is_ipv4() {
            continue;
        }
        // SAFETY: GetIpForwardTable2 initialized the route LUID in each row.
        let interface_luid = unsafe { row.InterfaceLuid.Value };
        if interface_luid != 0 {
            routes.push((interface_luid, gateway));
        }
    }
    routes.sort_unstable();
    routes.dedup();
    (routes, None)
}

fn luid_from_adapter_id(id: &str) -> Option<NET_LUID_LH> {
    let value = u64::from_str_radix(id.strip_prefix("luid-")?, 16).ok()?;
    Some(NET_LUID_LH { Value: value })
}

pub(super) fn sockaddr_inet(address: NetworkAddress) -> SOCKADDR_INET {
    let mut sockaddr = SOCKADDR_INET::default();
    match address.ip {
        IpAddr::V4(ip) => {
            let ipv4 = SOCKADDR_IN {
                sin_family: AF_INET,
                sin_addr: IN_ADDR {
                    S_un: IN_ADDR_0 {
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
                Anonymous: SOCKADDR_IN6_0 {
                    sin6_scope_id: address.scope_id,
                },
                ..Default::default()
            };
            sockaddr.Ipv6 = ipv6;
        }
    }
    sockaddr
}

pub(super) fn sockaddr_address(address: &SOCKADDR_INET) -> Option<NetworkAddress> {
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
            Some(NetworkAddress::with_scope(
                IpAddr::V6(std::net::Ipv6Addr::from(octets)),
                scope_id,
            ))
        }
        _ => None,
    }
}

pub(super) fn sockaddr_gateway(address: &SOCKADDR_INET) -> Option<NetworkAddress> {
    sockaddr_address(address).filter(|address| !address.ip.is_unspecified())
}
