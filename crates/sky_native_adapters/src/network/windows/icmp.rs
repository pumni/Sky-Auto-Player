use super::routes;
use super::{MAX_PROBE_REPLY_BYTES, MAX_PROBE_TIMEOUT_MS};
use crate::network::{ProbeOutcome, ProbeOutcomeKind, Route};
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::ptr;
use windows_sys::Win32::Foundation::{ERROR_TIMEOUT, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetBestRoute2, ICMP_ECHO_REPLY, ICMPV6_ECHO_REPLY_LH, IP_DEST_HOST_UNREACHABLE,
    IP_DEST_NET_UNREACHABLE, IP_DEST_PORT_UNREACHABLE, IP_DEST_PROT_UNREACHABLE, IP_REQ_TIMED_OUT,
    IP_SUCCESS, IP_TTL_EXPIRED_TRANSIT, Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle,
    IcmpCreateFile, IcmpSendEcho2Ex, MIB_IPFORWARD_ROW2,
};
use windows_sys::Win32::Networking::WinSock::{
    AF_INET6, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN6, SOCKADDR_IN6_0, SOCKADDR_INET,
};

pub fn probe_icmp(route: &Route, timeout_ms: u32) -> ProbeOutcome {
    let timeout_ms = timeout_ms.clamp(1, MAX_PROBE_TIMEOUT_MS);
    match (
        system_route_matches(route),
        route.source.ip,
        route.destination.ip,
    ) {
        (Ok(true), IpAddr::V4(source), IpAddr::V4(destination)) => {
            probe_ipv4(source, destination, timeout_ms)
        }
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
    let destination = routes::sockaddr_inet(route.destination);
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
    if result != 0 {
        return Err(format!(
            "GetBestRoute2 could not verify the operating-system route (Windows error {result})."
        ));
    }
    let source = routes::sockaddr_address(&best_source).ok_or_else(|| {
        "Windows did not return a usable operating-system route source address.".to_string()
    })?;
    Ok(best_route.InterfaceIndex == route.interface_index
        && source == route.source
        && routes::sockaddr_gateway(&best_route.NextHop) == route.gateway)
}

struct OwnedIcmpHandle(HANDLE);

impl Drop for OwnedIcmpHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper is constructed only from the v4/v6 ICMP handle
        // creation APIs and closes its handle exactly once.
        unsafe { IcmpCloseHandle(self.0) };
    }
}

fn probe_ipv4(source: Ipv4Addr, destination: Ipv4Addr, timeout_ms: u32) -> ProbeOutcome {
    // SAFETY: IcmpCreateFile has no input pointers and returns an owned handle.
    let handle = unsafe { IcmpCreateFile() };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return api_error("Could not create a Windows ICMPv4 handle.");
    }
    let _handle = OwnedIcmpHandle(handle);
    let mut reply = [0_u64; MAX_PROBE_REPLY_BYTES.div_ceil(size_of::<u64>())];
    // SAFETY: request data is null with length zero; reply is an aligned,
    // writable buffer; source and target are encoded in network byte order;
    // GetBestRoute2 verified this source/adapter route immediately before this
    // call; the timeout is capped at one second.
    let count = unsafe {
        IcmpSendEcho2Ex(
            handle,
            ptr::null_mut(),
            None,
            ptr::null(),
            u32::from_ne_bytes(source.octets()),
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
        return zero_reply_outcome(error, "IcmpSendEcho2Ex");
    }
    // SAFETY: a successful reply count means the API initialized the first
    // ICMP_ECHO_REPLY structure in the supplied aligned buffer.
    let response = unsafe { ptr::read_unaligned(reply.as_ptr().cast::<ICMP_ECHO_REPLY>()) };
    outcome_from_icmp_status(response.Status, f64::from(response.RoundTripTime))
}

fn probe_ipv6(route: &Route, timeout_ms: u32) -> ProbeOutcome {
    let (IpAddr::V6(source), IpAddr::V6(destination)) = (route.source.ip, route.destination.ip)
    else {
        return ProbeOutcome::error("IPv6 route addresses are inconsistent.", None);
    };
    // SAFETY: Icmp6CreateFile has no input pointers and returns an owned handle.
    let handle = unsafe { Icmp6CreateFile() };
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return api_error("Could not create a Windows ICMPv6 handle.");
    }
    let _handle = OwnedIcmpHandle(handle);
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
        return zero_reply_outcome(error, "Icmp6SendEcho2");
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
        Anonymous: SOCKADDR_IN6_0 {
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
    if is_unreachable_status(status) {
        return unreachable_outcome(status);
    }
    ProbeOutcome::error(
        "The ICMP API returned a status that is not a reply, timeout, or unreachable result.",
        Some(status),
    )
}

fn zero_reply_outcome(error: u32, api: &str) -> ProbeOutcome {
    if error == ERROR_TIMEOUT || error == IP_REQ_TIMED_OUT {
        return ProbeOutcome::timeout();
    }
    if is_unreachable_status(error) {
        return unreachable_outcome(error);
    }
    api_error_with_code(
        &format!("{api} failed before an ICMP reply was returned."),
        error,
    )
}

fn is_unreachable_status(status: u32) -> bool {
    matches!(
        status,
        IP_DEST_NET_UNREACHABLE
            | IP_DEST_HOST_UNREACHABLE
            | IP_DEST_PORT_UNREACHABLE
            | IP_DEST_PROT_UNREACHABLE
            | IP_TTL_EXPIRED_TRANSIT
    )
}

fn unreachable_outcome(status: u32) -> ProbeOutcome {
    ProbeOutcome {
        kind: ProbeOutcomeKind::Unreachable,
        round_trip_ms: None,
        system_code: Some(status),
        reason: Some(
            "The ICMP response reported that the destination could not be reached.".into(),
        ),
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
        assert_eq!(
            outcome_from_icmp_status(87, 0.0).kind,
            ProbeOutcomeKind::Error
        );
        assert_eq!(
            zero_reply_outcome(IP_REQ_TIMED_OUT, "IcmpSendEcho2").kind,
            ProbeOutcomeKind::Timeout
        );
        assert_eq!(
            zero_reply_outcome(IP_DEST_NET_UNREACHABLE, "IcmpSendEcho2").kind,
            ProbeOutcomeKind::Unreachable
        );
        assert_eq!(
            zero_reply_outcome(5, "IcmpSendEcho2").kind,
            ProbeOutcomeKind::Error
        );
    }
}
