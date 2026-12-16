#![cfg(windows)]

//! One ignored, test-only ETW qualification for owned loopback UDP peers.
//! This is not linked into the native adapter library or product binaries.

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME, GetLastError};
use windows_sys::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_DISABLE_PROVIDER,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_HEADER_FLAG_CLASSIC_HEADER, EVENT_RECORD,
    EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0, EVENT_TRACE_LOGFILEW_1,
    EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING, EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE,
    EVENT_TRACE_SYSTEM_LOGGER_MODE, EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD,
    PROCESS_TRACE_MODE_REAL_TIME, PROCESSTRACE_HANDLE, PROPERTY_DATA_DESCRIPTOR, ProcessTrace,
    SYSTEM_IO_KW_NETWORK, StartTraceW, SystemIoProviderGuid, TRACE_LEVEL_VERBOSE, TdhGetProperty,
    TdhGetPropertySize, UdpIpGuid, WNODE_FLAG_TRACED_GUID,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetProcessHandleCount, GetProcessTimes,
};
use windows_sys::core::GUID;

const AUTHORIZATION_ENV: &str = "SKY_ALLOW_SYSTEM_ETW_QUALIFICATION";
const AUTHORIZATION_VALUE: &str = "I_AUTHORIZE_BOUNDED_TEST_TRACE";
const MAX_TRACE_DURATION: Duration = Duration::from_secs(15);
const MAX_EVENTS: u64 = 20_000;
const MAX_PROPERTY_BYTES: u32 = 16;
const TRACE_BUFFER_KB: u32 = 16;
const TRACE_MIN_BUFFERS: u32 = 2;
const TRACE_MAX_BUFFERS: u32 = 4;
const DATAGRAM: [u8; 8] = *b"E1-owned";

#[derive(Clone, Copy)]
struct OwnedTuple {
    family: &'static str,
    local: SocketAddr,
    remote: SocketAddr,
}

struct FlowCounts {
    send: AtomicU64,
    receive: AtomicU64,
    size_sum: AtomicU64,
    size_count: AtomicU64,
    size_equal_payload: AtomicU64,
    size_min: AtomicU32,
    size_max: AtomicU32,
}

impl Default for FlowCounts {
    fn default() -> Self {
        Self {
            send: AtomicU64::default(),
            receive: AtomicU64::default(),
            size_sum: AtomicU64::default(),
            size_count: AtomicU64::default(),
            size_equal_payload: AtomicU64::default(),
            size_min: AtomicU32::new(u32::MAX),
            size_max: AtomicU32::default(),
        }
    }
}

struct EventCounts {
    owner_pid: u32,
    tuples: Vec<OwnedTuple>,
    flows: Vec<FlowCounts>,
    callbacks: AtomicU64,
    foreign_pid_discarded: AtomicU64,
    malformed_owned_events: AtomicU64,
    unmatched_owned_pid_events: AtomicU64,
    over_budget: AtomicBool,
    event_versions: AtomicU64,
}

impl EventCounts {
    fn new(tuples: Vec<OwnedTuple>) -> Self {
        let flows = (0..tuples.len()).map(|_| FlowCounts::default()).collect();
        Self {
            owner_pid: std::process::id(),
            tuples,
            flows,
            callbacks: AtomicU64::new(0),
            foreign_pid_discarded: AtomicU64::new(0),
            malformed_owned_events: AtomicU64::new(0),
            unmatched_owned_pid_events: AtomicU64::new(0),
            over_budget: AtomicBool::new(false),
            event_versions: AtomicU64::new(0),
        }
    }

    fn accept(&self, event: *const EVENT_RECORD) {
        let count = self.callbacks.fetch_add(1, Ordering::Relaxed) + 1;
        if count > MAX_EVENTS {
            self.over_budget.store(true, Ordering::Relaxed);
            return;
        }
        if event.is_null() {
            self.malformed_owned_events.fetch_add(1, Ordering::Relaxed);
            return;
        }

        // SAFETY: ProcessTrace supplies a live event record for this callback.
        let record = unsafe { &*event };
        // SystemIoProviderGuid enables this keyword; classic UDP records carry
        // the UdpIp event-class GUID instead of the system-provider GUID.
        if !same_guid(&record.EventHeader.ProviderId, &UdpIpGuid)
            || record.EventHeader.Flags & EVENT_HEADER_FLAG_CLASSIC_HEADER as u16 == 0
        {
            return;
        }
        let descriptor = record.EventHeader.EventDescriptor;
        let direction = match descriptor.Id {
            10 | 26 => Direction::Send,
            11 | 27 => Direction::Receive,
            _ => return,
        };
        if descriptor.Version >= 64 {
            self.malformed_owned_events.fetch_add(1, Ordering::Relaxed);
            return;
        }
        self.event_versions
            .fetch_or(1_u64 << descriptor.Version, Ordering::Relaxed);

        // Read only the documented PID first. Events from every other process
        // are discarded before addresses, ports, or other fields are queried.
        // SAFETY: event remains valid until this synchronous callback returns.
        let Some(pid) = (unsafe { property_u32(event, "PID") }) else {
            self.malformed_owned_events.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if pid != self.owner_pid {
            self.foreign_pid_discarded.fetch_add(1, Ordering::Relaxed);
            return;
        }

        // SAFETY: each TDH lookup is bounded and reads only one metadata field.
        let (
            Some(source),
            Some(destination),
            Some(source_port),
            Some(destination_port),
            Some(size),
        ) = (unsafe {
            (
                property_ip(event, "saddr"),
                property_ip(event, "daddr"),
                property_u16(event, "sport"),
                property_u16(event, "dport"),
                property_u32(event, "size"),
            )
        })
        else {
            self.malformed_owned_events.fetch_add(1, Ordering::Relaxed);
            return;
        };

        let index = self.tuples.iter().position(|tuple| match direction {
            Direction::Send => {
                source == tuple.local.ip()
                    && source_port == tuple.local.port()
                    && destination == tuple.remote.ip()
                    && destination_port == tuple.remote.port()
            }
            Direction::Receive => {
                source == tuple.remote.ip()
                    && source_port == tuple.remote.port()
                    && destination == tuple.local.ip()
                    && destination_port == tuple.local.port()
            }
        });
        let Some(index) = index else {
            self.unmatched_owned_pid_events
                .fetch_add(1, Ordering::Relaxed);
            return;
        };

        let flow = &self.flows[index];
        match direction {
            Direction::Send => {
                flow.send.fetch_add(1, Ordering::Relaxed);
            }
            Direction::Receive => {
                flow.receive.fetch_add(1, Ordering::Relaxed);
            }
        }
        flow.size_sum.fetch_add(u64::from(size), Ordering::Relaxed);
        flow.size_count.fetch_add(1, Ordering::Relaxed);
        flow.size_min.fetch_min(size, Ordering::Relaxed);
        flow.size_max.fetch_max(size, Ordering::Relaxed);
        if size == DATAGRAM.len() as u32 {
            flow.size_equal_payload.fetch_add(1, Ordering::Relaxed);
        }
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Send,
    Receive,
}

unsafe fn property_bytes(event: *const EVENT_RECORD, name: &str) -> Option<Vec<u8>> {
    let wide_name = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    let descriptor = PROPERTY_DATA_DESCRIPTOR {
        PropertyName: wide_name.as_ptr() as usize as u64,
        ArrayIndex: u32::MAX,
        Reserved: 0,
    };
    let mut size = 0_u32;
    // SAFETY: the property-name buffer and event record remain live for both calls.
    let status = unsafe { TdhGetPropertySize(event, 0, ptr::null(), 1, &descriptor, &mut size) };
    if status != ERROR_SUCCESS || size == 0 || size > MAX_PROPERTY_BYTES {
        return None;
    }
    let mut bytes = vec![0_u8; size as usize];
    // SAFETY: bytes has exactly the bounded size returned by TDH.
    let status = unsafe {
        TdhGetProperty(
            event,
            0,
            ptr::null(),
            1,
            &descriptor,
            size,
            bytes.as_mut_ptr(),
        )
    };
    (status == ERROR_SUCCESS).then_some(bytes)
}

unsafe fn property_u32(event: *const EVENT_RECORD, name: &str) -> Option<u32> {
    // SAFETY: caller uses this only from the live ETW event callback.
    let bytes = unsafe { property_bytes(event, name) }?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

unsafe fn property_u16(event: *const EVENT_RECORD, name: &str) -> Option<u16> {
    // SAFETY: caller uses this only from the live ETW event callback.
    let bytes = unsafe { property_bytes(event, name) }?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

unsafe fn property_ip(event: *const EVENT_RECORD, name: &str) -> Option<IpAddr> {
    // SAFETY: caller uses this only from the live ETW event callback.
    let bytes = unsafe { property_bytes(event, name) }?;
    match bytes.len() {
        4 => Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))),
        16 => Some(IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes).ok()?,
        ))),
        _ => None,
    }
}

unsafe extern "system" fn event_callback(event: *mut EVENT_RECORD) {
    if event.is_null() {
        return;
    }
    // SAFETY: OpenTraceW's Context is retained from Arc::into_raw until after
    // CloseTrace and ProcessTrace's consumer thread has joined.
    let context = unsafe { (*event).UserContext.cast::<EventCounts>() };
    if context.is_null() {
        return;
    }
    // SAFETY: the callback context remains live through this synchronous call.
    let counts = unsafe { &*context };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        counts.accept(event.cast_const());
    }))
    .is_err()
    {
        counts
            .malformed_owned_events
            .fetch_add(1, Ordering::Relaxed);
    }
}

struct TraceProperties {
    words: Vec<u64>,
    byte_length: usize,
    logger_name: Vec<u16>,
}

impl TraceProperties {
    fn new() -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!("SkyE1OwnedUdp-{}-{nonce:x}", std::process::id());
        let logger_name = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        let byte_length =
            size_of::<EVENT_TRACE_PROPERTIES>() + logger_name.len() * size_of::<u16>();
        Self {
            words: vec![0_u64; byte_length.div_ceil(size_of::<u64>())],
            byte_length,
            logger_name,
        }
    }

    fn pointer(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.words.as_mut_ptr().cast()
    }

    fn initialize(&mut self) {
        let logger_offset = size_of::<EVENT_TRACE_PROPERTIES>();
        let properties = self.pointer();
        // SAFETY: aligned storage contains the fixed header and appended UTF-16 name.
        unsafe {
            (*properties).Wnode.BufferSize = self.byte_length as u32;
            (*properties).Wnode.Guid = unique_session_guid();
            (*properties).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            (*properties).Wnode.ClientContext = 1;
            (*properties).BufferSize = TRACE_BUFFER_KB;
            (*properties).MinimumBuffers = TRACE_MIN_BUFFERS;
            (*properties).MaximumBuffers = TRACE_MAX_BUFFERS;
            (*properties).LogFileMode = EVENT_TRACE_REAL_TIME_MODE
                | EVENT_TRACE_SYSTEM_LOGGER_MODE
                | EVENT_TRACE_NO_PER_PROCESSOR_BUFFERING;
            (*properties).FlushTimer = 1;
            (*properties).LogFileNameOffset = 0;
            (*properties).LoggerNameOffset = logger_offset as u32;
            ptr::copy_nonoverlapping(
                self.logger_name.as_ptr(),
                self.words
                    .as_mut_ptr()
                    .cast::<u8>()
                    .add(logger_offset)
                    .cast::<u16>(),
                self.logger_name.len(),
            );
        }
    }
}

fn unique_session_guid() -> GUID {
    let value = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    GUID {
        data1: value as u32 ^ pid,
        data2: (value >> 32) as u16,
        data3: (value >> 48) as u16,
        data4: [
            (pid >> 24) as u8,
            (pid >> 16) as u8,
            (pid >> 8) as u8,
            pid as u8,
            (value >> 88) as u8,
            (value >> 96) as u8,
            (value >> 104) as u8,
            (value >> 112) as u8,
        ],
    }
}

struct OwnedSession {
    handle: CONTROLTRACE_HANDLE,
    properties: TraceProperties,
    started: bool,
    enabled: bool,
}

impl OwnedSession {
    fn start() -> Result<Self, u32> {
        let mut properties = TraceProperties::new();
        properties.initialize();
        let mut handle = CONTROLTRACE_HANDLE::default();
        // SAFETY: a unique name/GUID and live aligned property buffer belong to this test.
        let status = unsafe {
            StartTraceW(
                &mut handle,
                properties.logger_name.as_ptr(),
                properties.pointer(),
            )
        };
        if status != ERROR_SUCCESS {
            // Do not inspect, attach to, query, or stop any pre-existing session.
            return Err(status);
        }
        let mut session = Self {
            handle,
            properties,
            started: true,
            enabled: false,
        };
        // SAFETY: enable only the network keyword on the session this test created.
        let status = unsafe {
            EnableTraceEx2(
                session.handle,
                &SystemIoProviderGuid,
                EVENT_CONTROL_CODE_ENABLE_PROVIDER,
                TRACE_LEVEL_VERBOSE as u8,
                SYSTEM_IO_KW_NETWORK,
                0,
                0,
                ptr::null(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        session.enabled = true;
        Ok(session)
    }

    fn disable(&mut self) -> u32 {
        if !self.enabled {
            return ERROR_SUCCESS;
        }
        // SAFETY: disable only the provider enabled on this session handle.
        let status = unsafe {
            EnableTraceEx2(
                self.handle,
                &SystemIoProviderGuid,
                EVENT_CONTROL_CODE_DISABLE_PROVIDER,
                0,
                0,
                0,
                0,
                ptr::null(),
            )
        };
        if status == ERROR_SUCCESS {
            self.enabled = false;
        }
        status
    }

    fn stop(&mut self) -> u32 {
        if !self.started {
            return ERROR_SUCCESS;
        }
        // SAFETY: stop only the unique session created by this test.
        let status = unsafe {
            ControlTraceW(
                self.handle,
                self.properties.logger_name.as_ptr(),
                self.properties.pointer(),
                EVENT_TRACE_CONTROL_STOP,
            )
        };
        if status == ERROR_SUCCESS {
            self.started = false;
        }
        status
    }

    fn losses(&self) -> (u32, u32, u32, u32) {
        // SAFETY: the live aligned buffer contains the ETW properties header.
        let properties = unsafe {
            &*self
                .properties
                .words
                .as_ptr()
                .cast::<EVENT_TRACE_PROPERTIES>()
        };
        (
            properties.EventsLost,
            properties.LogBuffersLost,
            properties.RealTimeBuffersLost,
            properties.NumberOfBuffers,
        )
    }
}

impl Drop for OwnedSession {
    fn drop(&mut self) {
        let _ = self.disable();
        let _ = self.stop();
    }
}

struct TraceRun {
    session: Option<OwnedSession>,
    consumer_handle: Option<PROCESSTRACE_HANDLE>,
    consumer: Option<JoinHandle<u32>>,
    consumer_status: Option<u32>,
    raw_context: Option<*const EventCounts>,
    counts: Arc<EventCounts>,
    started_at: Instant,
    consumer_ready: Arc<AtomicBool>,
}

struct TraceSummary {
    elapsed_ms: u128,
    disable_status: u32,
    stop_status: u32,
    close_status: u32,
    process_trace_status: Option<u32>,
    events_lost: u32,
    log_buffers_lost: u32,
    realtime_buffers_lost: u32,
    buffers: u32,
}

impl TraceRun {
    fn start(counts: Arc<EventCounts>) -> Result<Self, u32> {
        let started_at = Instant::now();
        let session = OwnedSession::start()?;
        let raw_context = Arc::into_raw(counts.clone());
        let mut logfile = EVENT_TRACE_LOGFILEW {
            LoggerName: session.properties.logger_name.as_ptr().cast_mut(),
            Context: raw_context.cast_mut().cast::<c_void>(),
            Anonymous1: EVENT_TRACE_LOGFILEW_0 {
                ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD,
            },
            Anonymous2: EVENT_TRACE_LOGFILEW_1 {
                EventRecordCallback: Some(event_callback),
            },
            ..EVENT_TRACE_LOGFILEW::default()
        };
        // SAFETY: logger name and callback context remain live through ProcessTrace join.
        let handle = unsafe { OpenTraceW(&mut logfile) };
        if handle.Value == u64::MAX {
            // SAFETY: OpenTraceW failed before invoking callbacks; read its error immediately.
            let error = unsafe { GetLastError() };
            // SAFETY: no callback can use this Arc because OpenTraceW failed.
            unsafe { drop(Arc::from_raw(raw_context)) };
            drop(session);
            return Err(error);
        }
        let consumer_ready = Arc::new(AtomicBool::new(false));
        let ready = consumer_ready.clone();
        let consumer = match thread::Builder::new()
            .name("sky-e1-etw-consumer".into())
            .spawn(move || {
                ready.store(true, Ordering::Release);
                // SAFETY: valid handle from OpenTraceW; cleanup closes it after stopping the session.
                unsafe { ProcessTrace(&handle, 1, ptr::null(), ptr::null()) }
            }) {
            Ok(consumer) => consumer,
            Err(_) => {
                // SAFETY: this handle belongs to this test and its consumer never started.
                let _ = unsafe { CloseTrace(handle) };
                // SAFETY: the consumer never started and cannot call the callback.
                unsafe { drop(Arc::from_raw(raw_context)) };
                drop(session);
                return Err(8);
            }
        };
        Ok(Self {
            session: Some(session),
            consumer_handle: Some(handle),
            consumer: Some(consumer),
            consumer_status: None,
            raw_context: Some(raw_context),
            counts,
            started_at,
            consumer_ready,
        })
    }

    fn wait_for_consumer(&self) {
        let deadline = (Instant::now() + Duration::from_secs(1))
            .min(self.started_at + MAX_TRACE_DURATION - Duration::from_secs(2));
        while !self.consumer_ready.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert!(self.consumer_ready.load(Ordering::Acquire));
    }

    fn wait_for_owned_events(&self) {
        let deadline = (Instant::now() + Duration::from_secs(3))
            .min(self.started_at + MAX_TRACE_DURATION - Duration::from_secs(1));
        while !self.counts.all_flows_observed() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn finish(mut self) -> TraceSummary {
        let session = self
            .session
            .as_mut()
            .expect("TraceRun owns a started session");
        let disable_status = session.disable();
        let stop_status = session.stop();
        let (events_lost, log_buffers_lost, realtime_buffers_lost, buffers) = session.losses();
        let close_status = self.close_consumer();
        let process_trace_status = self.consumer_status;
        self.session.take();
        TraceSummary {
            elapsed_ms: self.started_at.elapsed().as_millis(),
            disable_status,
            stop_status,
            close_status,
            process_trace_status,
            events_lost,
            log_buffers_lost,
            realtime_buffers_lost,
            buffers,
        }
    }

    fn close_consumer(&mut self) -> u32 {
        let close_status = self
            .consumer_handle
            .take()
            .map(|handle| {
                // SAFETY: this is the consumer handle opened by this TraceRun only.
                unsafe { CloseTrace(handle) }
            })
            .unwrap_or(ERROR_SUCCESS);
        if let Some(consumer) = self.consumer.take() {
            self.consumer_status = consumer.join().ok();
            if let Some(raw_context) = self.raw_context.take() {
                // SAFETY: the consumer joined, so no callback can use this Arc pointer.
                unsafe { drop(Arc::from_raw(raw_context)) };
            }
        }
        close_status
    }
}

impl Drop for TraceRun {
    fn drop(&mut self) {
        if let Some(session) = self.session.as_mut() {
            let _ = session.disable();
            let _ = session.stop();
        }
        let _ = self.close_consumer();
    }
}

struct UdpDestination {
    socket: UdpSocket,
    address: SocketAddr,
}

struct UdpFamily {
    label: &'static str,
    sender: UdpSocket,
    sender_address: SocketAddr,
    destinations: Vec<UdpDestination>,
}

impl UdpFamily {
    fn bind(address: IpAddr, label: &'static str, destination_count: usize) -> io::Result<Self> {
        let timeout = Some(Duration::from_secs(1));
        let sender = UdpSocket::bind(SocketAddr::new(address, 0))?;
        sender.set_read_timeout(timeout)?;
        sender.set_write_timeout(timeout)?;
        let sender_address = sender.local_addr()?;
        let mut destinations = Vec::with_capacity(destination_count);
        for _ in 0..destination_count {
            let socket = UdpSocket::bind(SocketAddr::new(address, 0))?;
            socket.set_read_timeout(timeout)?;
            socket.set_write_timeout(timeout)?;
            let address = socket.local_addr()?;
            destinations.push(UdpDestination { socket, address });
        }
        Ok(Self {
            label,
            sender,
            sender_address,
            destinations,
        })
    }

    fn tuples(&self) -> Vec<OwnedTuple> {
        self.destinations
            .iter()
            .map(|destination| OwnedTuple {
                family: match self.label {
                    "IPv4" if destination.address.port() == self.destinations[0].address.port() => {
                        "IPv4-destination-1"
                    }
                    "IPv4" => "IPv4-destination-2",
                    _ => "IPv6-destination-1",
                },
                local: self.sender_address,
                remote: destination.address,
            })
            .collect()
    }

    fn exercise(&self) -> io::Result<()> {
        let mut buffer = [0_u8; DATAGRAM.len()];
        for destination in &self.destinations {
            self.sender.send_to(&DATAGRAM, destination.address)?;
            let (received, source) = destination.socket.recv_from(&mut buffer)?;
            if received != DATAGRAM.len() || source != self.sender_address {
                return Err(io::Error::other(
                    "owned UDP request did not match its fixture",
                ));
            }
            destination.socket.send_to(&DATAGRAM, self.sender_address)?;
            let (received, source) = self.sender.recv_from(&mut buffer)?;
            if received != DATAGRAM.len() || source != destination.address {
                return Err(io::Error::other(
                    "owned UDP reply did not match its fixture",
                ));
            }
        }
        Ok(())
    }
}

struct OwnedUdpPeers {
    ipv4: UdpFamily,
    ipv6: UdpFamily,
}

impl OwnedUdpPeers {
    fn create() -> io::Result<Self> {
        Ok(Self {
            ipv4: UdpFamily::bind(IpAddr::V4(Ipv4Addr::LOCALHOST), "IPv4", 2)?,
            ipv6: UdpFamily::bind(IpAddr::V6(Ipv6Addr::LOCALHOST), "IPv6", 1)?,
        })
    }

    fn tuples(&self) -> Vec<OwnedTuple> {
        let mut tuples = self.ipv4.tuples();
        tuples.extend(self.ipv6.tuples());
        tuples
    }

    fn exercise(&self) -> io::Result<()> {
        self.ipv4.exercise()?;
        self.ipv6.exercise()
    }
}

impl EventCounts {
    fn all_flows_observed(&self) -> bool {
        self.flows.iter().all(|flow| {
            flow.send.load(Ordering::Relaxed) > 0 && flow.receive.load(Ordering::Relaxed) > 0
        })
    }
}

struct ProcessResources {
    creation_100ns: u64,
    cpu_100ns: u64,
    handles: u32,
}

fn process_resources() -> io::Result<ProcessResources> {
    // SAFETY: GetCurrentProcess returns a pseudo handle valid for this process.
    let process = unsafe { GetCurrentProcess() };
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: GetCurrentProcess returns the current-process pseudo handle.
    let ok = unsafe { GetProcessTimes(process, &mut creation, &mut exit, &mut kernel, &mut user) };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut handles = 0_u32;
    // SAFETY: the pseudo handle is valid and `handles` is writable for this call.
    if unsafe { GetProcessHandleCount(process, &mut handles) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let to_u64 =
        |value: FILETIME| (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime);
    Ok(ProcessResources {
        creation_100ns: to_u64(creation),
        cpu_100ns: to_u64(kernel) + to_u64(user),
        handles,
    })
}

fn same_guid(left: &GUID, right: &GUID) -> bool {
    left.data1 == right.data1
        && left.data2 == right.data2
        && left.data3 == right.data3
        && left.data4 == right.data4
}

#[test]
#[ignore = "requires explicit owner authorization and an elevated test shell"]
fn test_only_system_io_udp_metadata_qualification() {
    if std::env::var(AUTHORIZATION_ENV).as_deref() != Ok(AUTHORIZATION_VALUE) {
        println!("ETW_QUALIFICATION=NOT_RUN reason=authorization_token_absent");
        return;
    }

    let peers = OwnedUdpPeers::create().expect("create owned IPv4/IPv6 loopback peers");
    let counts = Arc::new(EventCounts::new(peers.tuples()));
    let resources_before = process_resources().expect("read process resource baseline");
    let trace = match TraceRun::start(counts.clone()) {
        Ok(trace) => trace,
        Err(status) => {
            println!("ETW_QUALIFICATION=START_FAILED win32_status={status} traffic_sent=false");
            panic!("the authorized system trace could not start");
        }
    };
    trace.wait_for_consumer();
    peers
        .exercise()
        .expect("exchange only owned loopback UDP datagrams");
    trace.wait_for_owned_events();
    let summary = trace.finish();
    let resources_after = process_resources().expect("read process resource result");
    let incarnation_stable = resources_before.creation_100ns == resources_after.creation_100ns;
    let process_cpu_delta_us = resources_after
        .cpu_100ns
        .saturating_sub(resources_before.cpu_100ns)
        / 10;

    let flows = counts
        .tuples
        .iter()
        .zip(&counts.flows)
        .map(|(tuple, flow)| {
            format!(
                "{}(send:{},recv:{},size_count:{},size_total:{},size_min:{},size_max:{},size_equals_payload:{})",
                tuple.family,
                flow.send.load(Ordering::Relaxed),
                flow.receive.load(Ordering::Relaxed),
                flow.size_count.load(Ordering::Relaxed),
                flow.size_sum.load(Ordering::Relaxed),
                flow.size_min.load(Ordering::Relaxed),
                flow.size_max.load(Ordering::Relaxed),
                flow.size_equal_payload.load(Ordering::Relaxed),
            )
        })
        .collect::<Vec<_>>()
        .join(";");
    println!(
        "ETW_QUALIFICATION=RESULT elapsed_ms={} flows=[{}] callbacks={} foreign_pid_discarded={} malformed_owned_events={} unmatched_owned_pid_events={} event_version_mask=0x{:x} over_budget={} events_lost={} log_buffers_lost={} realtime_buffers_lost={} buffers={} disable_status={} stop_status={} close_status={} process_trace_status={:?} process_incarnation_stable={} handles_before={} handles_after={} process_cpu_delta_us={}",
        summary.elapsed_ms,
        flows,
        counts.callbacks.load(Ordering::Relaxed),
        counts.foreign_pid_discarded.load(Ordering::Relaxed),
        counts.malformed_owned_events.load(Ordering::Relaxed),
        counts.unmatched_owned_pid_events.load(Ordering::Relaxed),
        counts.event_versions.load(Ordering::Relaxed),
        counts.over_budget.load(Ordering::Relaxed),
        summary.events_lost,
        summary.log_buffers_lost,
        summary.realtime_buffers_lost,
        summary.buffers,
        summary.disable_status,
        summary.stop_status,
        summary.close_status,
        summary.process_trace_status,
        incarnation_stable,
        resources_before.handles,
        resources_after.handles,
        process_cpu_delta_us,
    );

    assert!(incarnation_stable, "test process identity changed");
    assert!(
        counts.all_flows_observed(),
        "not all owned UDP tuples were attributed"
    );
    assert!(!counts.over_budget.load(Ordering::Relaxed));
    assert_eq!(counts.malformed_owned_events.load(Ordering::Relaxed), 0);
    assert_eq!(counts.unmatched_owned_pid_events.load(Ordering::Relaxed), 0);
    assert_eq!(summary.events_lost, 0);
    assert_eq!(summary.log_buffers_lost, 0);
    assert_eq!(summary.realtime_buffers_lost, 0);
    assert_eq!(summary.disable_status, ERROR_SUCCESS);
    assert_eq!(summary.stop_status, ERROR_SUCCESS);
    assert_eq!(summary.close_status, ERROR_SUCCESS);
    assert_eq!(summary.process_trace_status, Some(ERROR_SUCCESS));
    assert!(summary.elapsed_ms <= MAX_TRACE_DURATION.as_millis());
    assert_eq!(resources_after.handles, resources_before.handles);
}
