#![cfg(windows)]

//! One ignored, test-only ETW qualification for owned loopback UDP peers.
//! This is not linked into the native adapter library or product binaries.

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_CTX_CLOSE_PENDING, ERROR_SUCCESS, FILETIME,
    GetLastError,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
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
    GetCurrentProcess, GetProcessHandleCount, GetProcessTimes, OpenProcessToken,
};
use windows_sys::core::GUID;

const AUTHORIZATION_ENV: &str = "SKY_ALLOW_SYSTEM_ETW_QUALIFICATION";
const AUTHORIZATION_VALUE: &str = "I_AUTHORIZE_BOUNDED_TEST_TRACE";
const MAX_TRACE_DURATION: Duration = Duration::from_secs(15);
const MAX_EVENTS: u64 = 20_000;
const CLEANUP_WAIT: Duration = Duration::from_secs(2);
const MAX_PROPERTY_BYTES: u32 = 16;
const TRACE_BUFFER_KB: u32 = 16;
const TRACE_MIN_BUFFERS: u32 = 2;
const TRACE_MAX_BUFFERS: u32 = 4;
const DATAGRAM: [u8; 8] = *b"E1-owned";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IpFamily {
    V4,
    V6,
}

impl IpFamily {
    fn label(self) -> &'static str {
        match self {
            Self::V4 => "IPv4",
            Self::V6 => "IPv6",
        }
    }
}

#[derive(Clone, Copy)]
struct OwnedTuple {
    family: IpFamily,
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
    v4_schema_failures: AtomicU64,
    v6_schema_failures: AtomicU64,
    v4_malformed_events: AtomicU64,
    v6_malformed_events: AtomicU64,
    v4_counterpart_events: AtomicU64,
    v6_counterpart_events: AtomicU64,
    v4_unmatched_events: AtomicU64,
    v6_unmatched_events: AtomicU64,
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
            v4_schema_failures: AtomicU64::new(0),
            v6_schema_failures: AtomicU64::new(0),
            v4_malformed_events: AtomicU64::new(0),
            v6_malformed_events: AtomicU64::new(0),
            v4_counterpart_events: AtomicU64::new(0),
            v6_counterpart_events: AtomicU64::new(0),
            v4_unmatched_events: AtomicU64::new(0),
            v6_unmatched_events: AtomicU64::new(0),
            over_budget: AtomicBool::new(false),
            event_versions: AtomicU64::new(0),
        }
    }

    fn accept(&self, context: &TraceContext, event: *const EVENT_RECORD) {
        let count = self.callbacks.fetch_add(1, Ordering::Relaxed) + 1;
        if count > MAX_EVENTS {
            self.over_budget.store(true, Ordering::Relaxed);
            context.request_cancel(CancelReason::EventBudget);
            return;
        }
        if context.elapsed() >= MAX_TRACE_DURATION {
            context.request_cancel(CancelReason::DurationLimit);
            return;
        }
        if event.is_null() {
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
        let Some((family, _)) = opcode_family(descriptor.Opcode) else {
            return;
        };

        // The documented UDP payload PID identifies the owning process. Read it
        // first, then discard foreign records before querying tuple properties.
        // SAFETY: event remains valid until this synchronous callback returns.
        let Some(pid) = (unsafe { property_u32(event, "PID") }) else {
            malformed_counter(self, family).fetch_add(1, Ordering::Relaxed);
            return;
        };
        if pid != self.owner_pid {
            self.foreign_pid_discarded.fetch_add(1, Ordering::Relaxed);
            return;
        }

        let (family, direction) = match classify_udp_event(
            pid,
            self.owner_pid,
            descriptor.Id,
            descriptor.Opcode,
            descriptor.Version,
        ) {
            EventClassification::ForeignProcess | EventClassification::Unrelated => return,
            EventClassification::UnsupportedSchema(family) => {
                schema_counter(self, family).fetch_add(1, Ordering::Relaxed);
                return;
            }
            EventClassification::Supported { family, direction } => (family, direction),
        };
        self.event_versions
            .fetch_or(1_u64 << descriptor.Version, Ordering::Relaxed);

        // SAFETY: each TDH lookup is bounded and reads only one metadata field.
        let (
            Some(source),
            Some(destination),
            Some(source_port),
            Some(destination_port),
            Some(size),
        ) = (unsafe {
            (
                property_ip(event, "saddr", family),
                property_ip(event, "daddr", family),
                property_port(event, "sport"),
                property_port(event, "dport"),
                property_u32(event, "size"),
            )
        })
        else {
            malformed_counter(self, family).fetch_add(1, Ordering::Relaxed);
            return;
        };

        self.record_udp_tuple_event(
            family,
            direction,
            SocketAddr::new(source, source_port),
            SocketAddr::new(destination, destination_port),
            size,
        );
    }

    fn record_udp_tuple_event(
        &self,
        family: IpFamily,
        direction: Direction,
        source: SocketAddr,
        destination: SocketAddr,
        size: u32,
    ) -> TupleAttribution {
        let attribution = attribute_owned_tuple(&self.tuples, direction, source, destination);
        let index = match attribution {
            TupleAttribution::Primary(index) => index,
            TupleAttribution::Counterpart(_) => {
                counterpart_counter(self, family).fetch_add(1, Ordering::Relaxed);
                return attribution;
            }
            TupleAttribution::Unmatched => {
                unmatched_counter(self, family).fetch_add(1, Ordering::Relaxed);
                return attribution;
            }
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
        attribution
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Direction {
    Send,
    Receive,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TupleAttribution {
    Primary(usize),
    Counterpart(usize),
    Unmatched,
}

fn attribute_owned_tuple(
    tuples: &[OwnedTuple],
    direction: Direction,
    source: SocketAddr,
    destination: SocketAddr,
) -> TupleAttribution {
    let matches = |tuple: &OwnedTuple, counterpart: bool| {
        let (expected_source, expected_destination) = match (direction, counterpart) {
            (Direction::Send, false) | (Direction::Receive, true) => (tuple.local, tuple.remote),
            (Direction::Receive, false) | (Direction::Send, true) => (tuple.remote, tuple.local),
        };
        source == expected_source && destination == expected_destination
    };

    if let Some(index) = tuples.iter().position(|tuple| matches(tuple, false)) {
        return TupleAttribution::Primary(index);
    }
    if let Some(index) = tuples.iter().position(|tuple| matches(tuple, true)) {
        return TupleAttribution::Counterpart(index);
    }
    TupleAttribution::Unmatched
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EventClassification {
    ForeignProcess,
    Unrelated,
    UnsupportedSchema(IpFamily),
    Supported {
        family: IpFamily,
        direction: Direction,
    },
}

fn opcode_family(opcode: u8) -> Option<(IpFamily, Direction)> {
    match opcode {
        10 => Some((IpFamily::V4, Direction::Send)),
        11 => Some((IpFamily::V4, Direction::Receive)),
        26 => Some((IpFamily::V6, Direction::Send)),
        27 => Some((IpFamily::V6, Direction::Receive)),
        _ => None,
    }
}

fn classify_udp_event(
    event_pid: u32,
    owner_pid: u32,
    id: u16,
    opcode: u8,
    version: u8,
) -> EventClassification {
    if event_pid != owner_pid {
        return EventClassification::ForeignProcess;
    }

    let Some((family, direction)) = opcode_family(opcode) else {
        return EventClassification::Unrelated;
    };
    // The Vista+ UdpIp and UdpIp_TypeGroup1 schemas use EventVersion(2) for
    // IPv4 as well as IPv6. Legacy UdpIp_V1 is intentionally unsupported.
    if id != 0 || version != 2 {
        return EventClassification::UnsupportedSchema(family);
    }
    EventClassification::Supported { family, direction }
}

fn schema_counter(counts: &EventCounts, family: IpFamily) -> &AtomicU64 {
    match family {
        IpFamily::V4 => &counts.v4_schema_failures,
        IpFamily::V6 => &counts.v6_schema_failures,
    }
}

fn malformed_counter(counts: &EventCounts, family: IpFamily) -> &AtomicU64 {
    match family {
        IpFamily::V4 => &counts.v4_malformed_events,
        IpFamily::V6 => &counts.v6_malformed_events,
    }
}

fn unmatched_counter(counts: &EventCounts, family: IpFamily) -> &AtomicU64 {
    match family {
        IpFamily::V4 => &counts.v4_unmatched_events,
        IpFamily::V6 => &counts.v6_unmatched_events,
    }
}

fn counterpart_counter(counts: &EventCounts, family: IpFamily) -> &AtomicU64 {
    match family {
        IpFamily::V4 => &counts.v4_counterpart_events,
        IpFamily::V6 => &counts.v6_counterpart_events,
    }
}

fn close_trace_status_accepted(status: u32) -> bool {
    matches!(status, ERROR_SUCCESS | ERROR_CTX_CLOSE_PENDING)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
enum CancelReason {
    None = 0,
    DurationLimit = 1,
    EventBudget = 2,
    FixtureDeadline = 3,
}

impl CancelReason {
    fn from_raw(value: u8) -> Self {
        match value {
            1 => Self::DurationLimit,
            2 => Self::EventBudget,
            3 => Self::FixtureDeadline,
            _ => Self::None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::DurationLimit => "duration_limit",
            Self::EventBudget => "event_budget",
            Self::FixtureDeadline => "fixture_deadline",
        }
    }
}

struct TraceContext {
    counts: Arc<EventCounts>,
    started_at: Instant,
    cancel_reason: AtomicU8,
}

impl TraceContext {
    fn new(counts: Arc<EventCounts>) -> Self {
        Self {
            counts,
            started_at: Instant::now(),
            cancel_reason: AtomicU8::new(CancelReason::None as u8),
        }
    }

    fn elapsed(&self) -> Duration {
        self.started_at.elapsed()
    }

    fn deadline(&self) -> Instant {
        self.started_at + MAX_TRACE_DURATION
    }

    fn request_cancel(&self, reason: CancelReason) {
        if reason != CancelReason::None {
            let _ = self.cancel_reason.compare_exchange(
                CancelReason::None as u8,
                reason as u8,
                Ordering::AcqRel,
                Ordering::Acquire,
            );
        }
    }

    fn reason(&self) -> CancelReason {
        CancelReason::from_raw(self.cancel_reason.load(Ordering::Acquire))
    }

    fn check_limits(&self) -> CancelReason {
        if self.elapsed() >= MAX_TRACE_DURATION {
            self.request_cancel(CancelReason::DurationLimit);
        } else if self.counts.callbacks.load(Ordering::Relaxed) > MAX_EVENTS {
            self.counts.over_budget.store(true, Ordering::Relaxed);
            self.request_cancel(CancelReason::EventBudget);
        }
        self.reason()
    }

    fn continue_buffer_processing(&self) -> bool {
        self.check_limits() == CancelReason::None
    }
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

fn decode_mof_port(bytes: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

unsafe fn property_port(event: *const EVENT_RECORD, name: &str) -> Option<u16> {
    // SAFETY: caller uses this only from the live ETW event callback.
    let bytes = unsafe { property_bytes(event, name) }?;
    decode_mof_port(&bytes)
}

fn decode_ip(family: IpFamily, bytes: &[u8]) -> Option<IpAddr> {
    match (family, bytes.len()) {
        (IpFamily::V4, 4) => Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?))),
        (IpFamily::V6, 16) => Some(IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes).ok()?,
        ))),
        _ => None,
    }
}

unsafe fn property_ip(event: *const EVENT_RECORD, name: &str, family: IpFamily) -> Option<IpAddr> {
    // SAFETY: caller uses this only from the live ETW event callback.
    let bytes = unsafe { property_bytes(event, name) }?;
    decode_ip(family, &bytes)
}

unsafe extern "system" fn event_callback(event: *mut EVENT_RECORD) {
    if event.is_null() {
        return;
    }
    // SAFETY: OpenTraceW's Context is retained until ProcessTrace returns.
    let context = unsafe { (*event).UserContext.cast::<TraceContext>() };
    if context.is_null() {
        return;
    }
    // SAFETY: the callback context remains live through this synchronous call.
    let trace_context = unsafe { &*context };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        trace_context
            .counts
            .accept(trace_context, event.cast_const());
    }))
    .is_err()
    {
        trace_context.request_cancel(CancelReason::FixtureDeadline);
    }
}

unsafe extern "system" fn buffer_callback(logfile: *mut EVENT_TRACE_LOGFILEW) -> u32 {
    if logfile.is_null() {
        return 0;
    }
    // SAFETY: ETW calls this with the live logfile passed to OpenTraceW.
    let context = unsafe { (*logfile).Context.cast::<TraceContext>() };
    if context.is_null() {
        return 0;
    }
    // SAFETY: raw Arc context remains live until ProcessTrace returns.
    let context = unsafe { &*context };
    u32::from(context.continue_buffer_processing())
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

#[derive(Clone, Copy)]
struct EtwFailure {
    phase: &'static str,
    status: u32,
}

impl OwnedSession {
    fn start() -> Result<Self, EtwFailure> {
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
            return Err(EtwFailure {
                phase: "start_session",
                status,
            });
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
            return Err(EtwFailure {
                phase: "enable_network_provider",
                status,
            });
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
    consumer: Option<JoinHandle<()>>,
    consumer_result: Option<Receiver<u32>>,
    consumer_status: Option<u32>,
    raw_context: Option<*const TraceContext>,
    context: Arc<TraceContext>,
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
    context_released: bool,
}

fn trace_is_clean(
    cancel_reason: CancelReason,
    counts: &EventCounts,
    summary: &TraceSummary,
) -> bool {
    cancel_reason == CancelReason::None
        && !counts.over_budget.load(Ordering::Relaxed)
        && summary.events_lost == 0
        && summary.log_buffers_lost == 0
        && summary.realtime_buffers_lost == 0
        && summary.disable_status == ERROR_SUCCESS
        && summary.stop_status == ERROR_SUCCESS
        && close_trace_status_accepted(summary.close_status)
        && summary.process_trace_status == Some(ERROR_SUCCESS)
        && summary.context_released
        && summary.elapsed_ms <= MAX_TRACE_DURATION.as_millis()
}

impl TraceRun {
    fn start(context: Arc<TraceContext>) -> Result<Self, EtwFailure> {
        let started_at = Instant::now();
        let session = OwnedSession::start()?;
        let raw_context = Arc::into_raw(context.clone());
        let mut logfile = EVENT_TRACE_LOGFILEW {
            LoggerName: session.properties.logger_name.as_ptr().cast_mut(),
            Context: raw_context.cast_mut().cast::<c_void>(),
            Anonymous1: EVENT_TRACE_LOGFILEW_0 {
                ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD,
            },
            Anonymous2: EVENT_TRACE_LOGFILEW_1 {
                EventRecordCallback: Some(event_callback),
            },
            BufferCallback: Some(buffer_callback),
            ..EVENT_TRACE_LOGFILEW::default()
        };
        // SAFETY: logger name and callback context remain live through ProcessTrace completion.
        let handle = unsafe { OpenTraceW(&mut logfile) };
        if handle.Value == u64::MAX {
            // SAFETY: OpenTraceW failed before invoking callbacks; read its error immediately.
            let error = unsafe { GetLastError() };
            // SAFETY: no callback can use this Arc because OpenTraceW failed.
            unsafe { drop(Arc::from_raw(raw_context)) };
            drop(session);
            return Err(EtwFailure {
                phase: "open_consumer",
                status: error,
            });
        }
        let consumer_ready = Arc::new(AtomicBool::new(false));
        let ready = consumer_ready.clone();
        let (consumer_sender, consumer_result) = mpsc::channel();
        let consumer = match thread::Builder::new()
            .name("sky-e1-etw-consumer".into())
            .spawn(move || {
                ready.store(true, Ordering::Release);
                // SAFETY: valid handle from OpenTraceW; cleanup closes it after stopping the session.
                let status = unsafe { ProcessTrace(&handle, 1, ptr::null(), ptr::null()) };
                let _ = consumer_sender.send(status);
            }) {
            Ok(consumer) => consumer,
            Err(_) => {
                // SAFETY: this handle belongs to this test and its consumer never started.
                let _ = unsafe { CloseTrace(handle) };
                // SAFETY: the consumer never started and cannot call the callback.
                unsafe { drop(Arc::from_raw(raw_context)) };
                drop(session);
                return Err(EtwFailure {
                    phase: "spawn_consumer",
                    status: 8,
                });
            }
        };
        Ok(Self {
            session: Some(session),
            consumer_handle: Some(handle),
            consumer: Some(consumer),
            consumer_result: Some(consumer_result),
            consumer_status: None,
            raw_context: Some(raw_context),
            context,
            started_at,
            consumer_ready,
        })
    }

    fn wait_for_consumer(&self) {
        let deadline = (Instant::now() + Duration::from_secs(1)).min(self.context.deadline());
        while !self.consumer_ready.load(Ordering::Acquire)
            && Instant::now() < deadline
            && self.context.check_limits() == CancelReason::None
        {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for_owned_events(&self) {
        let deadline = (Instant::now() + Duration::from_secs(3)).min(self.context.deadline());
        while !self.context.counts.all_flows_observed()
            && Instant::now() < deadline
            && self.context.check_limits() == CancelReason::None
        {
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn deadline(&self) -> Instant {
        self.context.deadline()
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
        let context_released = self.raw_context.is_none();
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
            context_released,
        }
    }

    fn close_consumer(&mut self) -> u32 {
        let mut close_status = ERROR_SUCCESS;
        if let Some(handle) = self.consumer_handle.as_ref().copied() {
            // SAFETY: this is the consumer handle opened by this TraceRun only.
            close_status = unsafe { CloseTrace(handle) };
            if close_trace_status_accepted(close_status) {
                // ERROR_CTX_CLOSE_PENDING means queued buffers are draining.
                self.consumer_handle = None;
            } else if let Some(session) = self.session.as_mut() {
                // Retry after stopping the owned logger; the operation is bounded.
                let _ = session.disable();
                let _ = session.stop();
                thread::sleep(Duration::from_millis(25));
                // SAFETY: retry this owned consumer handle after requesting owned-session stop.
                let retry = unsafe { CloseTrace(handle) };
                if close_trace_status_accepted(retry) {
                    close_status = retry;
                    self.consumer_handle = None;
                }
            }
        }

        if let Some(receiver) = self.consumer_result.take() {
            match receiver.recv_timeout(CLEANUP_WAIT) {
                Ok(status) => {
                    self.consumer_status = Some(status);
                    if let Some(raw_context) = self.raw_context.take() {
                        // SAFETY: ProcessTrace returned before signaling; callbacks can no longer use context.
                        unsafe { drop(Arc::from_raw(raw_context)) };
                    }
                }
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {
                    // The worker is detached below. Keep its callback Arc alive to prevent UAF.
                }
            }
        }
        // Dropping JoinHandle detaches a still-running worker without blocking this test.
        self.consumer.take();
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
    family: IpFamily,
    sender: UdpSocket,
    sender_address: SocketAddr,
    destinations: Vec<UdpDestination>,
}

impl UdpFamily {
    fn bind(family: IpFamily, address: IpAddr, destination_count: usize) -> io::Result<Self> {
        let sender = UdpSocket::bind(SocketAddr::new(address, 0))?;
        let sender_address = sender.local_addr()?;
        let mut destinations = Vec::with_capacity(destination_count);
        for _ in 0..destination_count {
            let socket = UdpSocket::bind(SocketAddr::new(address, 0))?;
            let address = socket.local_addr()?;
            destinations.push(UdpDestination { socket, address });
        }
        Ok(Self {
            family,
            sender,
            sender_address,
            destinations,
        })
    }

    fn tuples(&self) -> Vec<OwnedTuple> {
        self.destinations
            .iter()
            .map(|destination| OwnedTuple {
                family: self.family,
                local: self.sender_address,
                remote: destination.address,
            })
            .collect()
    }

    fn exercise_until(&self, deadline: Instant) -> io::Result<()> {
        let mut buffer = [0_u8; DATAGRAM.len()];
        for destination in &self.destinations {
            set_io_deadline(&self.sender, deadline, true)?;
            self.sender.send_to(&DATAGRAM, destination.address)?;
            set_io_deadline(&destination.socket, deadline, false)?;
            let (received, source) = destination.socket.recv_from(&mut buffer)?;
            if received != DATAGRAM.len() || source != self.sender_address {
                return Err(io::Error::other(
                    "owned UDP request did not match its fixture",
                ));
            }
            set_io_deadline(&destination.socket, deadline, true)?;
            destination.socket.send_to(&DATAGRAM, self.sender_address)?;
            set_io_deadline(&self.sender, deadline, false)?;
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

fn set_io_deadline(socket: &UdpSocket, deadline: Instant, write: bool) -> io::Result<()> {
    let remaining = deadline
        .checked_duration_since(Instant::now())
        .filter(|remaining| !remaining.is_zero())
        .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "fixture deadline elapsed"))?;
    let timeout = Some(remaining.min(Duration::from_secs(1)));
    if write {
        socket.set_write_timeout(timeout)
    } else {
        socket.set_read_timeout(timeout)
    }
}

struct OwnedUdpPeers {
    ipv4: Result<UdpFamily, io::ErrorKind>,
    ipv6: Result<UdpFamily, io::ErrorKind>,
}

impl OwnedUdpPeers {
    fn create() -> Self {
        Self {
            ipv4: UdpFamily::bind(IpFamily::V4, IpAddr::V4(Ipv4Addr::LOCALHOST), 2)
                .map_err(|error| error.kind()),
            ipv6: UdpFamily::bind(IpFamily::V6, IpAddr::V6(Ipv6Addr::LOCALHOST), 1)
                .map_err(|error| error.kind()),
        }
    }

    fn tuples(&self) -> Vec<OwnedTuple> {
        let mut tuples = self
            .ipv4
            .as_ref()
            .map_or_else(|_| Vec::new(), UdpFamily::tuples);
        tuples.extend(
            self.ipv6
                .as_ref()
                .map_or_else(|_| Vec::new(), UdpFamily::tuples),
        );
        tuples
    }

    fn exercise_until(&self, deadline: Instant) -> (Option<io::ErrorKind>, Option<io::ErrorKind>) {
        let ipv4 = self.ipv4.as_ref().map_or(None, |family| {
            family
                .exercise_until(deadline)
                .err()
                .map(|error| error.kind())
        });
        let ipv6 = self.ipv6.as_ref().map_or(None, |family| {
            family
                .exercise_until(deadline)
                .err()
                .map(|error| error.kind())
        });
        (ipv4, ipv6)
    }
}

impl EventCounts {
    fn all_flows_observed(&self) -> bool {
        !self.flows.is_empty()
            && self.flows.iter().all(|flow| {
                flow.send.load(Ordering::Relaxed) > 0 && flow.receive.load(Ordering::Relaxed) > 0
            })
    }

    fn family_flows_observed(&self, family: IpFamily) -> bool {
        let matching = self
            .tuples
            .iter()
            .zip(&self.flows)
            .filter(|(tuple, _)| tuple.family == family)
            .collect::<Vec<_>>();
        !matching.is_empty()
            && matching.iter().all(|(_, flow)| {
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

fn is_process_elevated() -> io::Result<bool> {
    let mut token = std::ptr::null_mut();
    // SAFETY: output pointer is valid and GetCurrentProcess returns a process pseudo-handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut elevation = TOKEN_ELEVATION::default();
    let mut returned = 0_u32;
    // SAFETY: elevation is writable for its declared size; token is closed below.
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        )
    };
    let error = (result == 0).then(io::Error::last_os_error);
    // SAFETY: token was returned by OpenProcessToken and is owned by this function.
    unsafe { CloseHandle(token) };
    if let Some(error) = error {
        Err(error)
    } else {
        Ok(elevation.TokenIsElevated != 0)
    }
}

fn family_status(
    family: IpFamily,
    peers: &OwnedUdpPeers,
    counts: &EventCounts,
    traffic_error: Option<io::ErrorKind>,
    trace_clean: bool,
) -> String {
    let peer = match family {
        IpFamily::V4 => &peers.ipv4,
        IpFamily::V6 => &peers.ipv6,
    };
    if let Err(error) = peer {
        return format!("{}=NOT_RUN(peer_bind_error:{error:?})", family.label());
    }
    let schemas = schema_counter(counts, family).load(Ordering::Relaxed);
    let malformed = malformed_counter(counts, family).load(Ordering::Relaxed);
    let unmatched = unmatched_counter(counts, family).load(Ordering::Relaxed);
    if schemas > 0 || malformed > 0 {
        return format!(
            "{}=SCHEMA_FAILURE(unsupported:{schemas},malformed:{malformed})",
            family.label()
        );
    }
    if let Some(error) = traffic_error {
        return format!("{}=NOT_QUALIFIED(peer_io_error:{error:?})", family.label());
    }
    if family_has_clean_attribution(counts, family) && trace_clean {
        return format!("{}=QUALIFIED", family.label());
    }
    format!(
        "{}=NOT_QUALIFIED(attributed_flows:{},unmatched:{unmatched})",
        family.label(),
        counts
            .tuples
            .iter()
            .zip(&counts.flows)
            .filter(|(tuple, flow)| {
                tuple.family == family
                    && flow.send.load(Ordering::Relaxed) > 0
                    && flow.receive.load(Ordering::Relaxed) > 0
            })
            .count(),
    )
}

fn family_has_clean_attribution(counts: &EventCounts, family: IpFamily) -> bool {
    counts.family_flows_observed(family)
        && unmatched_counter(counts, family).load(Ordering::Relaxed) == 0
}

#[test]
#[ignore = "requires explicit owner authorization and a voluntarily elevated test shell"]
fn test_only_system_io_udp_metadata_qualification() {
    if std::env::var(AUTHORIZATION_ENV).as_deref() != Ok(AUTHORIZATION_VALUE) {
        println!("ETW_QUALIFICATION=NOT_RUN reason=authorization_token_absent");
        panic!("authorization token absent; no ETW work was attempted");
    }
    match is_process_elevated() {
        Ok(true) => {}
        Ok(false) => {
            println!("ETW_QUALIFICATION=NOT_RUN reason=process_not_elevated");
            panic!("process is not elevated; no ETW work was attempted");
        }
        Err(error) => {
            println!(
                "ETW_QUALIFICATION=NOT_RUN reason=elevation_query_failed kind={:?}",
                error.kind()
            );
            panic!("could not verify process elevation; no ETW work was attempted");
        }
    }

    let peers = OwnedUdpPeers::create();
    let tuples = peers.tuples();
    if tuples.is_empty() {
        println!(
            "ETW_QUALIFICATION=NOT_RUN IPv4=NOT_RUN IPv6=NOT_RUN reason=no_owned_loopback_peer"
        );
        panic!("neither loopback address family could create an owned peer");
    }
    let counts = Arc::new(EventCounts::new(tuples));
    let context = Arc::new(TraceContext::new(counts.clone()));
    let resources_before = process_resources().expect("read process resource baseline");
    let trace = match TraceRun::start(context.clone()) {
        Ok(trace) => trace,
        Err(failure) => {
            if failure.status == ERROR_ACCESS_DENIED {
                println!(
                    "ETW_QUALIFICATION=ACCESS_DENIED phase={} win32_status={} IPv4=NOT_RUN IPv6=NOT_RUN traffic_sent=false",
                    failure.phase, failure.status
                );
            } else {
                println!(
                    "ETW_QUALIFICATION=NOT_QUALIFIED phase={} win32_status={} IPv4=NOT_RUN IPv6=NOT_RUN traffic_sent=false",
                    failure.phase, failure.status
                );
            }
            panic!("owned ETW session did not start cleanly");
        }
    };
    trace.wait_for_consumer();
    let (ipv4_io_error, ipv6_io_error) = peers.exercise_until(trace.deadline());
    trace.wait_for_owned_events();
    let summary = trace.finish();
    // ProcessTrace drains queued callbacks during finish. Read cancellation
    // after that drain so a late callback cannot be omitted from qualification.
    let cancel_reason = context.check_limits();
    let resources_after = process_resources().expect("read process resource result");
    let incarnation_stable = resources_before.creation_100ns == resources_after.creation_100ns;
    let process_cpu_delta_us = resources_after
        .cpu_100ns
        .saturating_sub(resources_before.cpu_100ns)
        / 10;
    let trace_clean = trace_is_clean(cancel_reason, &counts, &summary);

    let ipv4_status = family_status(IpFamily::V4, &peers, &counts, ipv4_io_error, trace_clean);
    let ipv6_status = family_status(IpFamily::V6, &peers, &counts, ipv6_io_error, trace_clean);
    let flows = counts
        .tuples
        .iter()
        .zip(&counts.flows)
        .map(|(tuple, flow)| {
            format!(
                "{}({}->{},send:{},recv:{},size_count:{},size_total:{},size_min:{},size_max:{},size_equals_payload:{})",
                tuple.family.label(),
                tuple.local.port(),
                tuple.remote.port(),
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
        "ETW_QUALIFICATION=RESULT {} {} elapsed_ms={} cancel_reason={} flows=[{}] callbacks={} foreign_pid_discarded={} v4_schema_failures={} v6_schema_failures={} v4_malformed={} v6_malformed={} v4_counterpart={} v6_counterpart={} v4_unmatched={} v6_unmatched={} event_version_mask=0x{:x} over_budget={} events_lost={} log_buffers_lost={} realtime_buffers_lost={} buffers={} disable_status={} stop_status={} close_status={} process_trace_status={:?} context_released={} process_incarnation_stable={} handles_before={} handles_after={} process_cpu_delta_us={}",
        ipv4_status,
        ipv6_status,
        summary.elapsed_ms,
        cancel_reason.label(),
        flows,
        counts.callbacks.load(Ordering::Relaxed),
        counts.foreign_pid_discarded.load(Ordering::Relaxed),
        counts.v4_schema_failures.load(Ordering::Relaxed),
        counts.v6_schema_failures.load(Ordering::Relaxed),
        counts.v4_malformed_events.load(Ordering::Relaxed),
        counts.v6_malformed_events.load(Ordering::Relaxed),
        counts.v4_counterpart_events.load(Ordering::Relaxed),
        counts.v6_counterpart_events.load(Ordering::Relaxed),
        counts.v4_unmatched_events.load(Ordering::Relaxed),
        counts.v6_unmatched_events.load(Ordering::Relaxed),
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
        summary.context_released,
        incarnation_stable,
        resources_before.handles,
        resources_after.handles,
        process_cpu_delta_us,
    );

    assert!(incarnation_stable, "test process identity changed");
    assert!(
        trace_clean,
        "trace limits or cleanup requirements were not met"
    );
    assert!(
        counts.all_flows_observed(),
        "not all owned UDP tuples were attributed"
    );
    assert_eq!(ipv4_status, "IPv4=QUALIFIED");
    assert_eq!(ipv6_status, "IPv6=QUALIFIED");
    assert_eq!(resources_after.handles, resources_before.handles);
}

#[cfg(test)]
mod deterministic_decoding_tests {
    use super::*;

    fn record_exchange(counts: &EventCounts, tuple_index: usize, tuple: OwnedTuple) {
        assert_eq!(
            counts.record_udp_tuple_event(
                tuple.family,
                Direction::Send,
                tuple.local,
                tuple.remote,
                DATAGRAM.len() as u32,
            ),
            TupleAttribution::Primary(tuple_index),
            "sender send is primary flow traffic"
        );
        assert_eq!(
            counts.record_udp_tuple_event(
                tuple.family,
                Direction::Receive,
                tuple.local,
                tuple.remote,
                DATAGRAM.len() as u32,
            ),
            TupleAttribution::Counterpart(tuple_index),
            "same-PID receiver side of the request is a counterpart"
        );
        assert_eq!(
            counts.record_udp_tuple_event(
                tuple.family,
                Direction::Receive,
                tuple.remote,
                tuple.local,
                DATAGRAM.len() as u32,
            ),
            TupleAttribution::Primary(tuple_index),
            "sender reply receive is primary flow traffic"
        );
        assert_eq!(
            counts.record_udp_tuple_event(
                tuple.family,
                Direction::Send,
                tuple.remote,
                tuple.local,
                DATAGRAM.len() as u32,
            ),
            TupleAttribution::Counterpart(tuple_index),
            "same-PID receiver reply send is a counterpart"
        );
    }

    fn clean_trace_summary() -> TraceSummary {
        TraceSummary {
            elapsed_ms: 1,
            disable_status: ERROR_SUCCESS,
            stop_status: ERROR_SUCCESS,
            close_status: ERROR_SUCCESS,
            process_trace_status: Some(ERROR_SUCCESS),
            events_lost: 0,
            log_buffers_lost: 0,
            realtime_buffers_lost: 0,
            buffers: 1,
            context_released: true,
        }
    }

    #[test]
    fn classic_udp_events_are_classified_by_opcode_and_supported_schema() {
        assert_eq!(
            classify_udp_event(7, 7, 0, 10, 2),
            EventClassification::Supported {
                family: IpFamily::V4,
                direction: Direction::Send
            }
        );
        assert_eq!(
            classify_udp_event(7, 7, 10, 0, 1),
            EventClassification::Unrelated,
            "classic event IDs must not substitute for EventDescriptor.Opcode"
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 11, 2),
            EventClassification::Supported {
                family: IpFamily::V4,
                direction: Direction::Receive
            }
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 26, 2),
            EventClassification::Supported {
                family: IpFamily::V6,
                direction: Direction::Send
            }
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 27, 2),
            EventClassification::Supported {
                family: IpFamily::V6,
                direction: Direction::Receive
            }
        );
        assert_eq!(
            classify_udp_event(7, 7, 10, 10, 1),
            EventClassification::UnsupportedSchema(IpFamily::V4)
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 10, 1),
            EventClassification::UnsupportedSchema(IpFamily::V4)
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 26, 1),
            EventClassification::UnsupportedSchema(IpFamily::V6)
        );
        assert_eq!(
            classify_udp_event(7, 7, 0, 1, 1),
            EventClassification::Unrelated
        );
    }

    #[test]
    fn foreign_process_is_discarded_before_schema_decoding() {
        assert_eq!(
            classify_udp_event(8, 7, u16::MAX, 10, u8::MAX),
            EventClassification::ForeignProcess
        );
    }

    #[test]
    fn mof_ports_are_network_order_and_require_two_bytes() {
        assert_eq!(decode_mof_port(&[0x12, 0x34]), Some(4660));
        assert_ne!(decode_mof_port(&[0x12, 0x34]), Some(0x3412));
        assert_eq!(decode_mof_port(&[0x12]), None);
        assert_eq!(decode_mof_port(&[0x12, 0x34, 0x56]), None);
    }

    #[test]
    fn addresses_require_the_classified_ip_family_width() {
        assert_eq!(
            decode_ip(IpFamily::V4, &[127, 0, 0, 1]),
            Some(IpAddr::V4(Ipv4Addr::LOCALHOST))
        );
        assert_eq!(decode_ip(IpFamily::V4, &[0; 16]), None);
        assert_eq!(decode_ip(IpFamily::V6, &[0; 4]), None);
        assert_eq!(
            decode_ip(IpFamily::V6, &Ipv6Addr::LOCALHOST.octets()),
            Some(IpAddr::V6(Ipv6Addr::LOCALHOST))
        );
    }

    #[test]
    fn duration_and_event_budget_cancel_buffer_processing() {
        let expired = TraceContext {
            counts: Arc::new(EventCounts::new(Vec::new())),
            started_at: Instant::now()
                .checked_sub(MAX_TRACE_DURATION)
                .expect("15 seconds can be subtracted from the monotonic clock"),
            cancel_reason: AtomicU8::new(CancelReason::None as u8),
        };
        assert!(!expired.continue_buffer_processing());
        assert_eq!(expired.reason(), CancelReason::DurationLimit);

        let counts = Arc::new(EventCounts::new(Vec::new()));
        counts.callbacks.store(MAX_EVENTS + 1, Ordering::Relaxed);
        let over_budget = TraceContext::new(counts.clone());
        assert!(!over_budget.continue_buffer_processing());
        assert_eq!(over_budget.reason(), CancelReason::EventBudget);
        assert!(counts.over_budget.load(Ordering::Relaxed));
    }

    #[test]
    fn close_trace_pending_is_accepted_as_async_completion() {
        assert!(close_trace_status_accepted(ERROR_SUCCESS));
        assert!(close_trace_status_accepted(ERROR_CTX_CLOSE_PENDING));
        assert!(!close_trace_status_accepted(ERROR_ACCESS_DENIED));
    }

    #[test]
    fn loopback_exchange_attributes_both_roles_and_rejects_unrelated_tuple() {
        let v4_local = SocketAddr::from(([127, 0, 0, 1], 31_000));
        let v4_remote_one = SocketAddr::from(([127, 0, 0, 1], 31_001));
        let v4_remote_two = SocketAddr::from(([127, 0, 0, 1], 31_002));
        let v6_local = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 32_000);
        let v6_remote = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 32_001);
        let tuples = vec![
            OwnedTuple {
                family: IpFamily::V4,
                local: v4_local,
                remote: v4_remote_one,
            },
            OwnedTuple {
                family: IpFamily::V4,
                local: v4_local,
                remote: v4_remote_two,
            },
            OwnedTuple {
                family: IpFamily::V6,
                local: v6_local,
                remote: v6_remote,
            },
        ];
        let counts = EventCounts::new(tuples.clone());

        record_exchange(&counts, 0, tuples[0]);
        record_exchange(&counts, 1, tuples[1]);
        record_exchange(&counts, 2, tuples[2]);

        assert!(counts.all_flows_observed());
        assert_eq!(counts.v4_counterpart_events.load(Ordering::Relaxed), 4);
        assert_eq!(counts.v6_counterpart_events.load(Ordering::Relaxed), 2);
        assert!(family_has_clean_attribution(&counts, IpFamily::V4));
        assert!(family_has_clean_attribution(&counts, IpFamily::V6));

        assert_eq!(
            counts.record_udp_tuple_event(
                IpFamily::V4,
                Direction::Send,
                v4_local,
                SocketAddr::from(([127, 0, 0, 1], 31_999)),
                DATAGRAM.len() as u32,
            ),
            TupleAttribution::Unmatched,
            "an unrelated same-PID endpoint must remain unmatched"
        );
        assert_eq!(counts.v4_unmatched_events.load(Ordering::Relaxed), 1);
        assert!(!family_has_clean_attribution(&counts, IpFamily::V4));
        assert!(family_has_clean_attribution(&counts, IpFamily::V6));
    }

    #[test]
    fn cancellation_during_drain_and_incomplete_cleanup_cannot_qualify() {
        let counts = EventCounts::new(Vec::new());
        let summary = clean_trace_summary();
        assert!(trace_is_clean(CancelReason::None, &counts, &summary));

        let context = TraceContext::new(Arc::new(EventCounts::new(Vec::new())));
        assert_eq!(context.check_limits(), CancelReason::None);
        // Models an event or buffer callback requesting cancellation during
        // consumer drain, after the pre-cleanup state would have been sampled.
        context.request_cancel(CancelReason::FixtureDeadline);
        let final_reason = context.check_limits();
        assert_eq!(final_reason, CancelReason::FixtureDeadline);
        assert!(!trace_is_clean(final_reason, &counts, &summary));

        let mut cleanup_timeout = clean_trace_summary();
        cleanup_timeout.process_trace_status = None;
        cleanup_timeout.context_released = false;
        assert!(!trace_is_clean(
            CancelReason::None,
            &counts,
            &cleanup_timeout
        ));

        let mut stop_unconfirmed = clean_trace_summary();
        stop_unconfirmed.stop_status = ERROR_ACCESS_DENIED;
        assert!(!trace_is_clean(
            CancelReason::None,
            &counts,
            &stop_unconfirmed
        ));

        let mut event_loss = clean_trace_summary();
        event_loss.events_lost = 1;
        assert!(!trace_is_clean(CancelReason::None, &counts, &event_loss));
    }
}
