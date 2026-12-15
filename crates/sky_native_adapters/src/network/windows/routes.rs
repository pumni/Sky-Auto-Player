use crate::network::{
    AdapterSnapshot, EndpointRoute, EndpointRouteStatus, InterfaceStatus, NetworkAdapter,
    NetworkAddress, Route,
};
use std::net::{IpAddr, Ipv4Addr};
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetBestRoute2, MIB_IPFORWARD_ROW2};
use windows_sys::Win32::NetworkManagement::Ndis::NET_LUID_LH;
use windows_sys::Win32::Networking::WinSock::{
    AF_INET, AF_INET6, IN_ADDR, IN_ADDR_0, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN, SOCKADDR_IN6,
    SOCKADDR_IN6_0, SOCKADDR_INET,
};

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
    destination: NetworkAddress,
) -> EndpointRoute {
    let destination_address = sockaddr_inet(destination);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: the destination and both outputs are initialized. Null LUID and
    // source select the operating system's best route without sending traffic.
    let result = unsafe {
        GetBestRoute2(
            ptr::null(),
            0,
            ptr::null(),
            &destination_address,
            0,
            &mut route,
            &mut source,
        )
    };
    if result != ERROR_SUCCESS {
        let status = match result {
            ERROR_NOT_FOUND => EndpointRouteStatus::NoRoute,
            ERROR_ACCESS_DENIED => EndpointRouteStatus::PermissionDenied,
            _ => EndpointRouteStatus::Error,
        };
        return EndpointRoute {
            status,
            interface_name: None,
            interface_index: None,
            source_address: None,
            gateway_address: None,
            reason: Some(format!("GetBestRoute2 returned Windows error {result}.")),
        };
    }

    let Some(source_address) = sockaddr_address(&source) else {
        return EndpointRoute {
            status: EndpointRouteStatus::Error,
            interface_name: None,
            interface_index: Some(route.InterfaceIndex),
            source_address: None,
            gateway_address: None,
            reason: Some("Windows did not return a usable route source address.".into()),
        };
    };
    let interface_index = route.InterfaceIndex;
    let interface_name = adapters.adapters.iter().find_map(|adapter| {
        let index = if destination.ip.is_ipv4() {
            adapter.interface_index
        } else {
            adapter.ipv6_interface_index
        };
        (index == interface_index).then(|| adapter.name.clone())
    });
    EndpointRoute {
        status: EndpointRouteStatus::Available,
        interface_name,
        interface_index: Some(interface_index),
        source_address: Some(source_address),
        gateway_address: sockaddr_gateway(&route.NextHop),
        reason: None,
    }
}

pub(super) fn collect_default_routes() -> (Vec<(u64, NetworkAddress)>, Option<String>) {
    let candidates = [
        (
            "IPv4",
            NetworkAddress::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED)),
        ),
        (
            "IPv6",
            NetworkAddress::new(IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED)),
        ),
    ];
    let mut routes = Vec::new();
    let mut failures = Vec::new();
    for (family, destination) in candidates {
        match default_route_for(destination) {
            Ok(Some(route)) => routes.push(route),
            Ok(None) => {}
            Err(reason) => failures.push(format!("{family} default route: {reason}")),
        }
    }
    routes.sort_unstable();
    routes.dedup();
    let reason = (!failures.is_empty()).then(|| failures.join(" "));
    (routes, reason)
}

fn default_route_for(destination: NetworkAddress) -> Result<Option<(u64, NetworkAddress)>, String> {
    let expected_ip = destination.ip;
    let destination_address = sockaddr_inet(destination);
    let mut route = MIB_IPFORWARD_ROW2::default();
    let mut source = SOCKADDR_INET::default();
    // SAFETY: the destination and both output structures are initialized and
    // valid for the read-only operating-system route query.
    let result = unsafe {
        GetBestRoute2(
            ptr::null(),
            0,
            ptr::null(),
            &destination_address,
            0,
            &mut route,
            &mut source,
        )
    };
    if result != ERROR_SUCCESS {
        if result == ERROR_NOT_FOUND {
            return Ok(None);
        }
        return Err(format!("GetBestRoute2 returned Windows error {result}."));
    }
    let prefix = sockaddr_address(&route.DestinationPrefix.Prefix)
        .ok_or_else(|| "Windows returned an invalid default-route prefix.".to_string())?;
    let source = sockaddr_address(&source)
        .ok_or_else(|| "Windows did not return a source for the default route.".to_string())?;
    if route.DestinationPrefix.PrefixLength != 0
        || prefix.ip != expected_ip
        || source.ip.is_ipv4() != expected_ip.is_ipv4()
    {
        return Err("the selected route is not a default route".into());
    }
    let gateway = sockaddr_gateway(&route.NextHop);
    // SAFETY: GetBestRoute2 initialized the route LUID on success.
    let interface_luid = unsafe { route.InterfaceLuid.Value };
    Ok(gateway.map(|gateway| (interface_luid, gateway)))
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
