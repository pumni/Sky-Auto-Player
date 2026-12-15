#![cfg(test)]

//! Bounded, test-only feasibility check for process-correlated network ETW.
//!
//! This module is not compiled into production builds. It creates one uniquely
//! named real-time system logger, enables only the System IO network keyword,
//! and retains aggregate counters for locally owned loopback tuples.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::{Read, Write};
use std::mem::{offset_of, size_of};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, TcpListener, TcpStream, UdpSocket};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS,
    GetLastError,
};
use windows_sys::Win32::System::Diagnostics::Etw::{
    CONTROLTRACE_HANDLE, CloseTrace, ControlTraceW, EVENT_CONTROL_CODE_DISABLE_PROVIDER,
    EVENT_CONTROL_CODE_ENABLE_PROVIDER, EVENT_PROPERTY_INFO, EVENT_RECORD,
    EVENT_TRACE_CONTROL_STOP, EVENT_TRACE_LOGFILEW, EVENT_TRACE_LOGFILEW_0, EVENT_TRACE_LOGFILEW_1,
    EVENT_TRACE_PROPERTIES, EVENT_TRACE_REAL_TIME_MODE, EVENT_TRACE_SYSTEM_LOGGER_MODE,
    EnableTraceEx2, OpenTraceW, PROCESS_TRACE_MODE_EVENT_RECORD, PROCESS_TRACE_MODE_REAL_TIME,
    PROCESSTRACE_HANDLE, PROPERTY_DATA_DESCRIPTOR, ProcessTrace, PropertyHasCustomSchema,
    PropertyStruct, SYSTEM_IO_KW_NETWORK, StartTraceW, SystemIoProviderGuid, TDH_INTYPE_BINARY,
    TDH_INTYPE_HEXINT32, TDH_INTYPE_HEXINT64, TDH_INTYPE_UINT8, TDH_INTYPE_UINT16,
    TDH_INTYPE_UINT32, TDH_INTYPE_UINT64, TRACE_EVENT_INFO, TRACE_LEVEL_VERBOSE,
    WNODE_FLAG_TRACED_GUID,
};
use windows_sys::core::GUID;

const AUTHORIZATION_ENV: &str = "SKY_ALLOW_SYSTEM_ETW_QUALIFICATION";
const AUTHORIZATION_VALUE: &str = "I_AUTHORIZE_BOUNDED_TEST_TRACE";
const MAX_TRACE_DURATION: Duration = Duration::from_secs(15);
const MAX_EVENTS_PER_TRACE: u64 = 20_000;
const MAX_SCHEMA_BYTES: usize = 64 * 1024;
const MAX_PROPERTIES_PER_EVENT: usize = 64;
const MAX_SCHEMA_CACHE_ENTRIES: usize = 128;
const TRACE_BUFFER_SIZE_KB: u32 = 16;
const TRACE_MINIMUM_BUFFERS: u32 = 2;
const TRACE_MAXIMUM_BUFFERS: u32 = 4;

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Protocol {
    Tcp,
    Udp,
}

impl Protocol {
    fn label(self) -> &'static str {
        match self {
            Self::Tcp => "TCP",
            Self::Udp => "UDP",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Send,
    Receive,
}

#[derive(Clone, Debug)]
struct OwnedTuple {
    family: &'static str,
    protocol: Protocol,
    local: IpAddr,
    local_port: u16,
    remote: IpAddr,
    remote_port: u16,
}

#[derive(Default)]
struct FlowCounters {
    events: AtomicU64,
    sends: AtomicU64,
    receives: AtomicU64,
    bytes: AtomicU64,
}

struct CallbackState {
    owner_pid: u32,
    flows: Vec<OwnedTuple>,
    counters: Vec<FlowCounters>,
    schema_cache: Mutex<HashMap<SchemaKey, Option<Arc<EventSchema>>>>,
    callbacks: AtomicU64,
    schema_errors: AtomicU64,
    schema_without_pid: AtomicU64,
    foreign_pid: AtomicU64,
    owned_pid_without_tuple: AtomicU64,
    foreign_tuple: AtomicU64,
    unknown_direction: AtomicU64,
    callback_panics: AtomicU64,
    over_budget: AtomicBool,
}

impl CallbackState {
    fn new(flows: Vec<OwnedTuple>) -> Self {
        let counters = (0..flows.len()).map(|_| FlowCounters::default()).collect();
        Self {
            owner_pid: std::process::id(),
            flows,
            counters,
            schema_cache: Mutex::new(HashMap::new()),
            callbacks: AtomicU64::new(0),
            schema_errors: AtomicU64::new(0),
            schema_without_pid: AtomicU64::new(0),
            foreign_pid: AtomicU64::new(0),
            owned_pid_without_tuple: AtomicU64::new(0),
            foreign_tuple: AtomicU64::new(0),
            unknown_direction: AtomicU64::new(0),
            callback_panics: AtomicU64::new(0),
            over_budget: AtomicBool::new(false),
        }
    }

    fn accept(&self, event: *const EVENT_RECORD) {
        let event_number = self.callbacks.fetch_add(1, Ordering::Relaxed) + 1;
        if event_number > MAX_EVENTS_PER_TRACE {
            self.over_budget.store(true, Ordering::Relaxed);
            return;
        }
        if event.is_null() {
            self.schema_errors.fetch_add(1, Ordering::Relaxed);
            return;
        }

        // The enabled provider is limited to system network events. Decode only
        // schema fields needed for PID/tuple attribution; never copy event data.
        let Some(schema) = self.schema_for_event(event) else {
            self.schema_errors.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` is the live nonnull record and `schema` came from that record.
        let Some(pid) = (unsafe { property_number(event, &schema, &["pid", "processid"]) }) else {
            self.schema_without_pid.fetch_add(1, Ordering::Relaxed);
            return;
        };
        if pid != u64::from(self.owner_pid) {
            self.foreign_pid.fetch_add(1, Ordering::Relaxed);
            return;
        }

        // SAFETY: `event` remains valid for this synchronous callback; the schema belongs to it.
        let Some(source) =
            (unsafe { property_address(event, &schema, &["saddr", "sourceaddress"]) })
        else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` remains valid for this callback and the schema came from this record.
        let Some(destination) = (unsafe {
            property_address(
                event,
                &schema,
                &["daddr", "destinationaddress", "destaddress"],
            )
        }) else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` remains valid for this callback and the schema came from this record.
        let Some(source_port) =
            (unsafe { property_number(event, &schema, &["sport", "sourceport"]) })
                .and_then(|value| u16::try_from(value).ok())
        else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` remains valid for this callback and the schema came from this record.
        let Some(destination_port) =
            (unsafe { property_number(event, &schema, &["dport", "destinationport", "destport"]) })
                .and_then(|value| u16::try_from(value).ok())
        else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` remains valid for this callback and the schema came from this record.
        let protocol = unsafe { property_number(event, &schema, &["protocol"]) }
            .and_then(|value| match value {
                6 => Some(Protocol::Tcp),
                17 => Some(Protocol::Udp),
                _ => None,
            })
            .or_else(|| protocol_from_event_name(&schema.event_name));
        let Some(protocol) = protocol else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` remains valid for this callback and the schema came from this record.
        let Some(bytes) =
            (unsafe { property_number(event, &schema, &["size", "bytes", "datalength"]) })
        else {
            self.owned_pid_without_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };

        let Some((index, _)) = self.flows.iter().enumerate().find(|(_, tuple)| {
            tuple.protocol == protocol
                && tuple_matches(tuple, source, source_port, destination, destination_port)
        }) else {
            self.foreign_tuple.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // SAFETY: `event` is the nonnull callback record validated above.
        let Some(direction) = event_direction(
            &schema.event_name,
            unsafe { (*event).EventHeader.EventDescriptor.Id },
            protocol,
        ) else {
            self.unknown_direction.fetch_add(1, Ordering::Relaxed);
            return;
        };

        let counter = &self.counters[index];
        counter.events.fetch_add(1, Ordering::Relaxed);
        counter.bytes.fetch_add(bytes, Ordering::Relaxed);
        match direction {
            Direction::Send => {
                counter.sends.fetch_add(1, Ordering::Relaxed);
            }
            Direction::Receive => {
                counter.receives.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    fn schema_for_event(&self, event: *const EVENT_RECORD) -> Option<Arc<EventSchema>> {
        // SAFETY: this private method is called only after `accept` rejects null event pointers.
        let key = unsafe { SchemaKey::from_event(event)? };
        if let Ok(cache) = self.schema_cache.lock()
            && let Some(schema) = cache.get(&key)
        {
            return schema.clone();
        }
        // SAFETY: the callback retains this nonnull event record until `accept` returns.
        let schema = unsafe { event_schema(event) }.map(Arc::new);
        if let Ok(mut cache) = self.schema_cache.lock()
            && cache.len() < MAX_SCHEMA_CACHE_ENTRIES
        {
            cache.insert(key, schema.clone());
        }
        schema
    }
}

#[derive(Clone)]
struct EventSchema {
    event_name: String,
    fields: HashMap<String, u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct SchemaKey {
    provider: [u8; 16],
    event_id: u16,
    version: u8,
    opcode: u8,
    task: u16,
    channel: u8,
    level: u8,
}

impl SchemaKey {
    unsafe fn from_event(event: *const EVENT_RECORD) -> Option<Self> {
        if event.is_null() {
            return None;
        }
        // SAFETY: caller supplies a live EVENT_RECORD from ProcessTrace.
        let record = unsafe { &*event };
        let provider = record.EventHeader.ProviderId;
        let descriptor = record.EventHeader.EventDescriptor;
        let mut provider_bytes = [0_u8; 16];
        provider_bytes[..4].copy_from_slice(&provider.data1.to_le_bytes());
        provider_bytes[4..6].copy_from_slice(&provider.data2.to_le_bytes());
        provider_bytes[6..8].copy_from_slice(&provider.data3.to_le_bytes());
        provider_bytes[8..].copy_from_slice(&provider.data4);
        Some(Self {
            provider: provider_bytes,
            event_id: descriptor.Id,
            version: descriptor.Version,
            opcode: descriptor.Opcode,
            task: descriptor.Task,
            channel: descriptor.Channel,
            level: descriptor.Level,
        })
    }
}

unsafe fn event_schema(event: *const EVENT_RECORD) -> Option<EventSchema> {
    let mut size = 0_u32;
    // SAFETY: the first TDH call deliberately supplies a null output buffer to
    // obtain its bounded required size for this event's runtime schema.
    let status = unsafe {
        windows_sys::Win32::System::Diagnostics::Etw::TdhGetEventInformation(
            event,
            0,
            ptr::null(),
            ptr::null_mut(),
            &mut size,
        )
    };
    if status != ERROR_INSUFFICIENT_BUFFER || size == 0 || size as usize > MAX_SCHEMA_BYTES {
        return None;
    }
    let words = (size as usize).div_ceil(size_of::<u64>());
    let mut storage = vec![0_u64; words];
    // SAFETY: the aligned allocation is at least `size` bytes and can hold the
    // TRACE_EVENT_INFO returned by TDH.
    let status = unsafe {
        windows_sys::Win32::System::Diagnostics::Etw::TdhGetEventInformation(
            event,
            0,
            ptr::null(),
            storage.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size as usize > storage.len() * size_of::<u64>() {
        return None;
    }
    let used_bytes = size as usize;
    if used_bytes < size_of::<TRACE_EVENT_INFO>() {
        return None;
    }
    // SAFETY: TDH initialized the header in the aligned buffer and the size
    // check above proves the complete fixed-size header is present.
    let info = unsafe { &*storage.as_ptr().cast::<TRACE_EVENT_INFO>() };
    let count = usize::try_from(info.TopLevelPropertyCount)
        .ok()?
        .min(MAX_PROPERTIES_PER_EVENT);
    let props_offset = offset_of!(TRACE_EVENT_INFO, EventPropertyInfoArray);
    if props_offset.saturating_add(count.saturating_mul(size_of::<
        windows_sys::Win32::System::Diagnostics::Etw::EVENT_PROPERTY_INFO,
    >()))
        > used_bytes
    {
        return None;
    }
    // SAFETY: `props_offset` and the capped property count fit inside the TDH-sized buffer.
    let props = unsafe {
        storage
            .as_ptr()
            .cast::<u8>()
            .add(props_offset)
            .cast::<EVENT_PROPERTY_INFO>()
    };
    let base = storage.as_ptr().cast::<u8>();
    // SAFETY: TDH fills `EventNameOffset` for TRACE_EVENT_INFO returned for this event.
    let event_name_offset = unsafe { info.Anonymous1.EventNameOffset } as usize;
    let event_name = utf16_at(base, used_bytes, event_name_offset).unwrap_or_default();
    let mut fields = HashMap::with_capacity(count);
    for index in 0..count {
        // SAFETY: `props_offset` and the bounded count were validated above.
        let property = unsafe { ptr::read_unaligned(props.add(index)) };
        let Some(name) = utf16_at(base, used_bytes, property.NameOffset as usize) else {
            continue;
        };
        if property.Flags & PropertyStruct != 0 {
            continue;
        }
        // SAFETY: the property was confirmed scalar above; the flag selects
        // the common schema fields for the correct union member.
        let in_type = unsafe {
            if property.Flags & PropertyHasCustomSchema != 0 {
                property.Anonymous1.customSchemaType.InType
            } else {
                property.Anonymous1.nonStructType.InType
            }
        };
        fields.insert(normalize_property_name(&name), in_type);
    }
    Some(EventSchema { event_name, fields })
}

fn utf16_at(base: *const u8, length: usize, offset: usize) -> Option<String> {
    if offset == 0 || offset >= length || !offset.is_multiple_of(size_of::<u16>()) {
        return None;
    }
    let available = (length - offset) / size_of::<u16>();
    // SAFETY: offset is in the TDH-validated buffer and the slice length stays
    // within that buffer. UTF-16 values are read only until the in-buffer NUL.
    let units = unsafe { std::slice::from_raw_parts(base.add(offset).cast::<u16>(), available) };
    let end = units.iter().position(|unit| *unit == 0)?;
    Some(String::from_utf16_lossy(&units[..end]))
}

fn normalize_property_name(name: &str) -> String {
    name.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

unsafe fn property_bytes(
    event: *const EVENT_RECORD,
    schema: &EventSchema,
    aliases: &[&str],
) -> Option<(Vec<u8>, u16)> {
    let (name, in_type) = aliases.iter().find_map(|alias| {
        let name = normalize_property_name(alias);
        schema
            .fields
            .get(&name)
            .copied()
            .map(|in_type| (name, in_type))
    })?;
    let wide_name = name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let descriptor = PROPERTY_DATA_DESCRIPTOR {
        PropertyName: wide_name.as_ptr() as usize as u64,
        ArrayIndex: u32::MAX,
        Reserved: 0,
    };
    let mut size = 0_u32;
    // SAFETY: descriptor points to a live NUL-terminated field name and the
    // event/schema were supplied by TDH during this callback.
    let status = unsafe {
        windows_sys::Win32::System::Diagnostics::Etw::TdhGetPropertySize(
            event,
            0,
            ptr::null(),
            1,
            &descriptor,
            &mut size,
        )
    };
    if status != ERROR_SUCCESS || size == 0 || size > 16 {
        return None;
    }
    let mut bytes = vec![0_u8; size as usize];
    // SAFETY: output storage is sized by TDH, capped at 16 bytes, and all
    // descriptors remain alive for the duration of this call.
    let status = unsafe {
        windows_sys::Win32::System::Diagnostics::Etw::TdhGetProperty(
            event,
            0,
            ptr::null(),
            1,
            &descriptor,
            size,
            bytes.as_mut_ptr(),
        )
    };
    (status == ERROR_SUCCESS).then_some((bytes, in_type))
}

unsafe fn property_number(
    event: *const EVENT_RECORD,
    schema: &EventSchema,
    aliases: &[&str],
) -> Option<u64> {
    // SAFETY: callers use this only inside the ETW callback with its live record and schema.
    let (bytes, in_type) = unsafe { property_bytes(event, schema, aliases) }?;
    match bytes.len() {
        1 if in_type == TDH_INTYPE_UINT8 as u16 => Some(u64::from(bytes[0])),
        2 if in_type == TDH_INTYPE_UINT16 as u16 => {
            Some(u64::from(u16::from_le_bytes(bytes.try_into().ok()?)))
        }
        4 if in_type == TDH_INTYPE_UINT32 as u16 || in_type == TDH_INTYPE_HEXINT32 as u16 => {
            Some(u64::from(u32::from_le_bytes(bytes.try_into().ok()?)))
        }
        8 if in_type == TDH_INTYPE_UINT64 as u16 || in_type == TDH_INTYPE_HEXINT64 as u16 => {
            Some(u64::from_le_bytes(bytes.try_into().ok()?))
        }
        _ => None,
    }
}

unsafe fn property_address(
    event: *const EVENT_RECORD,
    schema: &EventSchema,
    aliases: &[&str],
) -> Option<IpAddr> {
    // SAFETY: callers use this only inside the ETW callback with its live record and schema.
    let (bytes, in_type) = unsafe { property_bytes(event, schema, aliases) }?;
    match bytes.len() {
        4 if in_type == TDH_INTYPE_UINT32 as u16 || in_type == TDH_INTYPE_HEXINT32 as u16 => {
            Some(IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?)))
        }
        16 if in_type == TDH_INTYPE_BINARY as u16 => Some(IpAddr::V6(Ipv6Addr::from(
            <[u8; 16]>::try_from(bytes).ok()?,
        ))),
        _ => None,
    }
}

fn protocol_from_event_name(event_name: &str) -> Option<Protocol> {
    let name = event_name.to_ascii_lowercase();
    if name.contains("udp") {
        Some(Protocol::Udp)
    } else if name.contains("tcp") {
        Some(Protocol::Tcp)
    } else {
        None
    }
}

fn event_direction(event_name: &str, event_id: u16, protocol: Protocol) -> Option<Direction> {
    let name = event_name.to_ascii_lowercase();
    if name.contains("send") {
        return Some(Direction::Send);
    }
    if name.contains("receive") || name.contains("recv") {
        return Some(Direction::Receive);
    }
    if protocol == Protocol::Udp {
        return match event_id {
            10 | 26 => Some(Direction::Send),
            11 | 27 => Some(Direction::Receive),
            _ => None,
        };
    }
    None
}

fn tuple_matches(
    tuple: &OwnedTuple,
    source: IpAddr,
    source_port: u16,
    destination: IpAddr,
    destination_port: u16,
) -> bool {
    (source == tuple.local
        && source_port == tuple.local_port
        && destination == tuple.remote
        && destination_port == tuple.remote_port)
        || (source == tuple.remote
            && source_port == tuple.remote_port
            && destination == tuple.local
            && destination_port == tuple.local_port)
}

unsafe extern "system" fn event_record_callback(event: *mut EVENT_RECORD) {
    if event.is_null() {
        return;
    }
    // SAFETY: ProcessTrace passes the context pointer supplied to OpenTraceW;
    // TraceRun holds its Arc until after CloseTrace and the consumer joins.
    let context = unsafe { (*event).UserContext.cast::<CallbackState>() };
    if context.is_null() {
        return;
    }
    // SAFETY: the context pointer was produced from Arc::into_raw and remains
    // alive until the trace consumer has exited. Panics stay inside this FFI.
    let state = unsafe { &*context };
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        state.accept(event.cast_const());
    }))
    .is_err()
    {
        state.callback_panics.fetch_add(1, Ordering::Relaxed);
    }
}

struct TraceProperties {
    words: Vec<u64>,
    byte_length: usize,
    logger_name: Vec<u16>,
}

impl TraceProperties {
    fn new() -> Self {
        let sequence = NEXT_SESSION.fetch_add(1, Ordering::Relaxed);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let name = format!(
            "SkyNetworkQualification-{}-{now:x}-{sequence:x}",
            std::process::id()
        );
        let logger_name = name
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<_>>();
        let byte_length =
            size_of::<EVENT_TRACE_PROPERTIES>() + logger_name.len() * size_of::<u16>();
        let words = vec![0_u64; byte_length.div_ceil(size_of::<u64>())];
        Self {
            words,
            byte_length,
            logger_name,
        }
    }

    fn pointer(&mut self) -> *mut EVENT_TRACE_PROPERTIES {
        self.words.as_mut_ptr().cast()
    }

    fn initialize(&mut self) {
        let name_offset = size_of::<EVENT_TRACE_PROPERTIES>();
        let properties = self.pointer();
        // SAFETY: the aligned properties allocation includes the fixed
        // EVENT_TRACE_PROPERTIES header plus the appended logger name.
        unsafe {
            (*properties).Wnode.BufferSize = self.byte_length as u32;
            (*properties).Wnode.Guid = unique_session_guid();
            (*properties).Wnode.Flags = WNODE_FLAG_TRACED_GUID;
            (*properties).Wnode.ClientContext = 1;
            (*properties).BufferSize = TRACE_BUFFER_SIZE_KB;
            (*properties).MinimumBuffers = TRACE_MINIMUM_BUFFERS;
            (*properties).MaximumBuffers = TRACE_MAXIMUM_BUFFERS;
            (*properties).LogFileMode = EVENT_TRACE_REAL_TIME_MODE | EVENT_TRACE_SYSTEM_LOGGER_MODE;
            (*properties).FlushTimer = 1;
            (*properties).LogFileNameOffset = 0;
            (*properties).LoggerNameOffset = name_offset as u32;
            ptr::copy_nonoverlapping(
                self.logger_name.as_ptr(),
                self.words
                    .as_mut_ptr()
                    .cast::<u8>()
                    .add(name_offset)
                    .cast::<u16>(),
                self.logger_name.len(),
            );
        }
    }
}

fn unique_session_guid() -> GUID {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let pid = std::process::id();
    GUID {
        data1: (now as u32) ^ pid,
        data2: (now >> 32) as u16,
        data3: (now >> 48) as u16,
        data4: [
            (pid >> 24) as u8,
            (pid >> 16) as u8,
            (pid >> 8) as u8,
            pid as u8,
            (now >> 88) as u8,
            (now >> 96) as u8,
            (now >> 104) as u8,
            (now >> 112) as u8,
        ],
    }
}

struct OwnedSystemTrace {
    handle: CONTROLTRACE_HANDLE,
    properties: TraceProperties,
    started: bool,
    provider_enabled: bool,
}

struct TraceLossCounters {
    events_lost: u32,
    log_buffers_lost: u32,
    realtime_buffers_lost: u32,
}

impl OwnedSystemTrace {
    fn start() -> Result<Self, u32> {
        let mut properties = TraceProperties::new();
        properties.initialize();
        let mut handle = CONTROLTRACE_HANDLE::default();
        // SAFETY: the logger name and aligned properties buffer remain valid
        // for StartTraceW. The name/GUID are unique; on collision we return
        // without querying, stopping, or attaching to any existing session.
        let status = unsafe {
            StartTraceW(
                &mut handle,
                properties.logger_name.as_ptr(),
                properties.pointer(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(status);
        }
        let mut trace = Self {
            handle,
            properties,
            started: true,
            provider_enabled: false,
        };
        // SAFETY: this is the newly created logger handle. Only the System IO
        // network keyword is enabled, with no stack-walk or payload filters.
        let status = unsafe {
            EnableTraceEx2(
                trace.handle,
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
        trace.provider_enabled = true;
        Ok(trace)
    }

    fn disable_provider(&mut self) -> u32 {
        if !self.provider_enabled {
            return ERROR_SUCCESS;
        }
        // SAFETY: this disables only the provider enabled on this owned logger.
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
            self.provider_enabled = false;
        }
        status
    }

    fn stop(&mut self) -> (u32, TraceLossCounters) {
        if !self.started {
            return (ERROR_SUCCESS, self.loss_counters());
        }
        let properties = self.properties.pointer();
        // SAFETY: the handle, unique logger name, and writable properties
        // buffer belong to this test-created session.
        let status = unsafe {
            ControlTraceW(
                self.handle,
                self.properties.logger_name.as_ptr(),
                properties,
                EVENT_TRACE_CONTROL_STOP,
            )
        };
        if status == ERROR_SUCCESS {
            self.started = false;
        }
        (status, self.loss_counters())
    }

    fn loss_counters(&self) -> TraceLossCounters {
        // SAFETY: StopTrace/StartTrace initialized the fixed header in this
        // still-live aligned storage.
        let properties = unsafe {
            &*self
                .properties
                .words
                .as_ptr()
                .cast::<EVENT_TRACE_PROPERTIES>()
        };
        TraceLossCounters {
            events_lost: properties.EventsLost,
            log_buffers_lost: properties.LogBuffersLost,
            realtime_buffers_lost: properties.RealTimeBuffersLost,
        }
    }
}

impl Drop for OwnedSystemTrace {
    fn drop(&mut self) {
        let _ = self.disable_provider();
        let _ = self.stop();
    }
}

struct TraceRun {
    session: Option<OwnedSystemTrace>,
    consumer_handle: Option<PROCESSTRACE_HANDLE>,
    consumer: Option<JoinHandle<u32>>,
    consumer_status: Option<u32>,
    raw_callback_state: Option<*const CallbackState>,
    callback_state: Arc<CallbackState>,
    started_at: Instant,
    consumer_ready: Arc<AtomicBool>,
    last_close_status: u32,
}

struct TraceRunSummary {
    elapsed_ms: u128,
    process_trace_status: Option<u32>,
    close_trace_status: u32,
    stop_status: u32,
    stop_retry_status: u32,
    disable_status: u32,
    loss: TraceLossCounters,
    callback_state: Arc<CallbackState>,
}

impl TraceRun {
    fn start(flows: Vec<OwnedTuple>) -> Result<Self, u32> {
        let started_at = Instant::now();
        let session = OwnedSystemTrace::start()?;
        let callback_state = Arc::new(CallbackState::new(flows));
        let raw_callback_state = Arc::into_raw(callback_state.clone());
        let mut logfile = EVENT_TRACE_LOGFILEW {
            LoggerName: session.properties.logger_name.as_ptr().cast_mut(),
            Context: raw_callback_state.cast_mut().cast::<c_void>(),
            Anonymous1: EVENT_TRACE_LOGFILEW_0 {
                ProcessTraceMode: PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD,
            },
            Anonymous2: EVENT_TRACE_LOGFILEW_1 {
                EventRecordCallback: Some(event_record_callback),
            },
            ..EVENT_TRACE_LOGFILEW::default()
        };
        // SAFETY: the live logger name and callback context are valid, and the
        // context Arc is retained until the consumer is closed and joined.
        let handle = unsafe { OpenTraceW(&mut logfile) };
        if handle.Value == u64::MAX {
            // SAFETY: retrieve the calling thread's error immediately after OpenTraceW failed.
            let error = unsafe { GetLastError() };
            // SAFETY: OpenTraceW failed before callbacks could use this raw Arc.
            unsafe { drop(Arc::from_raw(raw_callback_state)) };
            drop(session);
            return Err(error);
        }
        let consumer_ready = Arc::new(AtomicBool::new(false));
        let ready = consumer_ready.clone();
        let trace_handle = handle;
        let consumer = match thread::Builder::new()
            .name("sky-etw-qualification-consumer".into())
            .spawn(move || {
                ready.store(true, Ordering::Release);
                // SAFETY: the handle was opened above and is closed only after
                // this ProcessTrace call has been asked to finish.
                unsafe { ProcessTrace(&trace_handle, 1, ptr::null(), ptr::null()) }
            }) {
            Ok(consumer) => consumer,
            Err(_) => {
                // SAFETY: the consumer thread never started and the event
                // callback has not run, so the raw Arc can be reclaimed here.
                unsafe { drop(Arc::from_raw(raw_callback_state)) };
                // SAFETY: this is the trace handle opened by this test.
                let _ = unsafe { CloseTrace(handle) };
                drop(session);
                return Err(8);
            }
        };
        Ok(Self {
            session: Some(session),
            consumer_handle: Some(handle),
            consumer: Some(consumer),
            consumer_status: None,
            raw_callback_state: Some(raw_callback_state),
            callback_state,
            started_at,
            consumer_ready,
            last_close_status: ERROR_SUCCESS,
        })
    }

    fn finish(mut self) -> TraceRunSummary {
        let (disable_status, stop_status, stop_retry_status, loss) = {
            let session = self.session.as_mut().expect("trace run owns its logger");
            let disable_status = session.disable_provider();
            let (stop_status, loss) = session.stop();
            let (stop_retry_status, final_loss) = if stop_status == ERROR_SUCCESS {
                (ERROR_SUCCESS, loss)
            } else {
                session.stop()
            };
            (disable_status, stop_status, stop_retry_status, final_loss)
        };
        self.close_consumer();
        self.session.take();
        TraceRunSummary {
            elapsed_ms: self.started_at.elapsed().as_millis(),
            process_trace_status: self.consumer_status,
            close_trace_status: self.last_close_status,
            stop_status,
            stop_retry_status,
            disable_status,
            loss,
            callback_state: self.callback_state.clone(),
        }
    }

    fn wait_for_consumer(&self) {
        let deadline = (Instant::now() + Duration::from_secs(1))
            .min(self.started_at + MAX_TRACE_DURATION - Duration::from_secs(2));
        while !self.consumer_ready.load(Ordering::Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_for_flow_directions(&self) {
        let deadline = (Instant::now() + Duration::from_secs(3))
            .min(self.started_at + MAX_TRACE_DURATION - Duration::from_secs(1));
        while !self.callback_state.counters.iter().all(|counter| {
            counter.sends.load(Ordering::Relaxed) > 0
                && counter.receives.load(Ordering::Relaxed) > 0
        }) && Instant::now() < deadline
            && !self.callback_state.over_budget.load(Ordering::Relaxed)
        {
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn peer_deadline(&self) -> Instant {
        self.started_at + MAX_TRACE_DURATION - Duration::from_secs(2)
    }

    fn close_consumer(&mut self) {
        let mut close_status = ERROR_SUCCESS;
        if let Some(handle) = self.consumer_handle.take() {
            // SAFETY: this handle was opened by this TraceRun only.
            close_status = unsafe { CloseTrace(handle) };
        }
        self.last_close_status = close_status;
        if let Some(consumer) = self.consumer.take() {
            self.consumer_status = consumer.join().ok();
        }
        if let Some(raw) = self.raw_callback_state.take() {
            // SAFETY: the ProcessTrace thread has joined, so no callback can
            // retain or access this raw Arc pointer any longer.
            unsafe { drop(Arc::from_raw(raw)) };
        }
    }
}

impl Drop for TraceRun {
    fn drop(&mut self) {
        if let Some(session) = self.session.as_mut() {
            let _ = session.disable_provider();
            let _ = session.stop();
        }
        self.close_consumer();
    }
}

struct TcpPeers {
    outbound: TcpStream,
    inbound: TcpStream,
    tuple: OwnedTuple,
}

struct UdpPeers {
    sender: UdpSocket,
    receiver: UdpSocket,
    tuple: OwnedTuple,
}

struct OwnedPeers {
    tcp4: TcpPeers,
    udp4: UdpPeers,
    tcp6: Option<TcpPeers>,
    udp6: Option<UdpPeers>,
}

impl OwnedPeers {
    fn create() -> Result<Self, String> {
        let tcp4 = tcp_peers(IpAddr::V4(Ipv4Addr::LOCALHOST), "IPv4")?;
        let udp4 = udp_peers(IpAddr::V4(Ipv4Addr::LOCALHOST), "IPv4")?;
        let tcp6 = tcp_peers(IpAddr::V6(Ipv6Addr::LOCALHOST), "IPv6").ok();
        let udp6 = udp_peers(IpAddr::V6(Ipv6Addr::LOCALHOST), "IPv6").ok();
        Ok(Self {
            tcp4,
            udp4,
            tcp6,
            udp6,
        })
    }

    fn tuples(&self) -> Vec<OwnedTuple> {
        let mut tuples = vec![self.tcp4.tuple.clone(), self.udp4.tuple.clone()];
        if let Some(tcp6) = &self.tcp6 {
            tuples.push(tcp6.tuple.clone());
        }
        if let Some(udp6) = &self.udp6 {
            tuples.push(udp6.tuple.clone());
        }
        tuples
    }

    fn exercise(&mut self, deadline: Instant) -> Result<(), String> {
        if Instant::now() + Duration::from_secs(2) >= deadline {
            return Ok(());
        }
        for _ in 0..1 {
            if Instant::now() + Duration::from_secs(2) >= deadline {
                break;
            }
            exchange_tcp(&mut self.tcp4)?;
            exchange_udp(&self.udp4)?;
            if let Some(tcp6) = &mut self.tcp6 {
                exchange_tcp(tcp6)?;
            }
            if let Some(udp6) = &self.udp6 {
                exchange_udp(udp6)?;
            }
        }
        Ok(())
    }
}

fn tcp_peers(address: IpAddr, family: &'static str) -> Result<TcpPeers, String> {
    let listener = TcpListener::bind((address, 0)).map_err(|error| error.to_string())?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let listener_address = listener.local_addr().map_err(|error| error.to_string())?;
    let outbound = TcpStream::connect_timeout(&listener_address, Duration::from_secs(1))
        .map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(1);
    let inbound = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => return Err(error.to_string()),
        }
    };
    configure_tcp(&outbound)?;
    configure_tcp(&inbound)?;
    let local = outbound.local_addr().map_err(|error| error.to_string())?;
    let remote = outbound.peer_addr().map_err(|error| error.to_string())?;
    Ok(TcpPeers {
        outbound,
        inbound,
        tuple: OwnedTuple {
            family,
            protocol: Protocol::Tcp,
            local: local.ip(),
            local_port: local.port(),
            remote: remote.ip(),
            remote_port: remote.port(),
        },
    })
}

fn configure_tcp(stream: &TcpStream) -> Result<(), String> {
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .and_then(|_| stream.set_write_timeout(Some(Duration::from_millis(100))))
        .and_then(|_| stream.set_nodelay(true))
        .map_err(|error| error.to_string())
}

fn udp_peers(address: IpAddr, family: &'static str) -> Result<UdpPeers, String> {
    let sender = UdpSocket::bind((address, 0)).map_err(|error| error.to_string())?;
    let receiver = UdpSocket::bind((address, 0)).map_err(|error| error.to_string())?;
    sender
        .set_read_timeout(Some(Duration::from_millis(100)))
        .and_then(|_| sender.set_write_timeout(Some(Duration::from_millis(100))))
        .and_then(|_| receiver.set_read_timeout(Some(Duration::from_millis(100))))
        .and_then(|_| receiver.set_write_timeout(Some(Duration::from_millis(100))))
        .map_err(|error| error.to_string())?;
    let local = sender.local_addr().map_err(|error| error.to_string())?;
    let remote = receiver.local_addr().map_err(|error| error.to_string())?;
    Ok(UdpPeers {
        sender,
        receiver,
        tuple: OwnedTuple {
            family,
            protocol: Protocol::Udp,
            local: local.ip(),
            local_port: local.port(),
            remote: remote.ip(),
            remote_port: remote.port(),
        },
    })
}

fn exchange_tcp(peers: &mut TcpPeers) -> Result<(), String> {
    let mut outbound_buffer = [0_u8; 8];
    let mut inbound_buffer = [0_u8; 8];
    peers
        .outbound
        .write_all(&[0x5a; 8])
        .map_err(|error| error.to_string())?;
    peers
        .inbound
        .read_exact(&mut inbound_buffer)
        .map_err(|error| error.to_string())?;
    peers
        .inbound
        .write_all(&[0xa5; 8])
        .map_err(|error| error.to_string())?;
    peers
        .outbound
        .read_exact(&mut outbound_buffer)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn exchange_udp(peers: &UdpPeers) -> Result<(), String> {
    let mut buffer = [0_u8; 8];
    peers
        .sender
        .send_to(
            &[0x5a; 8],
            peers
                .receiver
                .local_addr()
                .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    peers
        .receiver
        .recv_from(&mut buffer)
        .map_err(|error| error.to_string())?;
    peers
        .receiver
        .send_to(
            &[0xa5; 8],
            peers
                .sender
                .local_addr()
                .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?;
    peers
        .sender
        .recv_from(&mut buffer)
        .map_err(|error| error.to_string())?;
    Ok(())
}

fn failure_state(error: u32) -> &'static str {
    match error {
        ERROR_ACCESS_DENIED | 1314 => "ACCESS DENIED",
        1 | 50 | 120 | 127 => "UNSUPPORTED",
        ERROR_ALREADY_EXISTS => "UNSUPPORTED_SESSION_COLLISION",
        _ => "UNAVAILABLE",
    }
}

fn print_summary(summary: &TraceRunSummary, peers: &OwnedPeers) {
    let state = &summary.callback_state;
    let fully_observed = state.counters.iter().all(|counters| {
        counters.sends.load(Ordering::Relaxed) > 0 && counters.receives.load(Ordering::Relaxed) > 0
    });
    let no_loss_or_resource_guard = summary.loss.events_lost == 0
        && summary.loss.log_buffers_lost == 0
        && summary.loss.realtime_buffers_lost == 0
        && !state.over_budget.load(Ordering::Relaxed)
        && state.callback_panics.load(Ordering::Relaxed) == 0;
    let cleanup_acknowledged = summary.disable_status == ERROR_SUCCESS
        && summary.stop_status == ERROR_SUCCESS
        && summary.stop_retry_status == ERROR_SUCCESS
        && summary.close_trace_status == ERROR_SUCCESS
        && summary.process_trace_status == Some(ERROR_SUCCESS);
    let has_owned_activity = state
        .counters
        .iter()
        .any(|counters| counters.events.load(Ordering::Relaxed) > 0);
    let overall = if fully_observed && no_loss_or_resource_guard && cleanup_acknowledged {
        "QUALIFIED"
    } else if !has_owned_activity
        && (state.schema_errors.load(Ordering::Relaxed) > 0
            || state.schema_without_pid.load(Ordering::Relaxed) > 0
            || state.owned_pid_without_tuple.load(Ordering::Relaxed) > 0
            || state.unknown_direction.load(Ordering::Relaxed) > 0)
    {
        "UNSUPPORTED"
    } else {
        "PARTIAL"
    };
    let flow_summary = state
        .flows
        .iter()
        .zip(&state.counters)
        .map(|(flow, counters)| {
            let sends = counters.sends.load(Ordering::Relaxed);
            let receives = counters.receives.load(Ordering::Relaxed);
            let events = counters.events.load(Ordering::Relaxed);
            let bytes = counters.bytes.load(Ordering::Relaxed);
            let status = if events > 0 && sends > 0 && receives > 0 {
                "QUALIFIED"
            } else if events > 0 {
                "PARTIAL"
            } else {
                "NOT OBSERVED"
            };
            format!(
                "{} {}={status}(events:{events},send:{sends},receive:{receives},bytes:{bytes})",
                flow.family,
                flow.protocol.label()
            )
        })
        .collect::<Vec<_>>()
        .join(";");
    let ipv6_tcp = if peers.tcp6.is_some() {
        "available"
    } else {
        "unsupported"
    };
    let ipv6_udp = if peers.udp6.is_some() {
        "available"
    } else {
        "unsupported"
    };
    let loss = &summary.loss;
    println!(
        "ETW_QUALIFICATION={overall} elapsed_ms={} flow_results=[{}] ipv6_tcp={} ipv6_udp={} callbacks={} schema_errors={} schema_without_pid={} foreign_pid_discarded={} owned_pid_without_tuple={} foreign_tuple_discarded={} unknown_direction={} callback_panics={} over_event_budget={} lost_events={} lost_log_buffers={} lost_realtime_buffers={} disable_status={} stop_status={} stop_retry_status={} close_status={} process_trace_status={:?} buffers=16KBx{}..{} event_limit={} duration_limit_ms={}",
        summary.elapsed_ms,
        flow_summary,
        ipv6_tcp,
        ipv6_udp,
        state.callbacks.load(Ordering::Relaxed),
        state.schema_errors.load(Ordering::Relaxed),
        state.schema_without_pid.load(Ordering::Relaxed),
        state.foreign_pid.load(Ordering::Relaxed),
        state.owned_pid_without_tuple.load(Ordering::Relaxed),
        state.foreign_tuple.load(Ordering::Relaxed),
        state.unknown_direction.load(Ordering::Relaxed),
        state.callback_panics.load(Ordering::Relaxed),
        state.over_budget.load(Ordering::Relaxed),
        loss.events_lost,
        loss.log_buffers_lost,
        loss.realtime_buffers_lost,
        summary.disable_status,
        summary.stop_status,
        summary.stop_retry_status,
        summary.close_trace_status,
        summary.process_trace_status,
        TRACE_MINIMUM_BUFFERS,
        TRACE_MAXIMUM_BUFFERS,
        MAX_EVENTS_PER_TRACE,
        MAX_TRACE_DURATION.as_millis(),
    );
}

#[test]
#[ignore = "requires owner authorization for a bounded system-level metadata trace"]
fn test_only_system_io_network_metadata_qualification() {
    if std::env::var(AUTHORIZATION_ENV).as_deref() != Ok(AUTHORIZATION_VALUE) {
        println!("ETW_QUALIFICATION=NOT RUN reason=explicit local authorization token absent");
        return;
    }
    let mut peers = match OwnedPeers::create() {
        Ok(peers) => peers,
        Err(error) => {
            println!(
                "ETW_QUALIFICATION=UNAVAILABLE reason=owned IPv4 loopback peers could not be created: {error}"
            );
            return;
        }
    };
    let flows = peers.tuples();
    let trace = match TraceRun::start(flows) {
        Ok(trace) => trace,
        Err(error) => {
            println!(
                "ETW_QUALIFICATION={} win32_error={} note=existing sessions were not opened or stopped",
                failure_state(error),
                error
            );
            return;
        }
    };
    trace.wait_for_consumer();
    if let Err(error) = peers.exercise(trace.peer_deadline()) {
        panic!("owned bounded loopback TCP/UDP exchange failed: {error}");
    }
    trace.wait_for_flow_directions();
    let summary = trace.finish();
    print_summary(&summary, &peers);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuple_match_requires_both_owned_addresses_ports_and_protocol() {
        let tuple = OwnedTuple {
            family: "IPv4",
            protocol: Protocol::Tcp,
            local: "127.0.0.1".parse().unwrap(),
            local_port: 30_001,
            remote: "127.0.0.1".parse().unwrap(),
            remote_port: 30_002,
        };
        assert!(tuple_matches(
            &tuple,
            tuple.local,
            tuple.local_port,
            tuple.remote,
            tuple.remote_port
        ));
        assert!(tuple_matches(
            &tuple,
            tuple.remote,
            tuple.remote_port,
            tuple.local,
            tuple.local_port
        ));
        assert!(!tuple_matches(
            &tuple,
            tuple.local,
            tuple.local_port,
            tuple.remote,
            tuple.remote_port + 1
        ));
    }
}
