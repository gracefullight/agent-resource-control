//! Host disk I/O counters (TRF-012; Phase 4 traffic-polish Lane B). The sum
//! of every `IOBlockStorageDriver` instance's `Statistics` dictionary
//! (`Bytes (Read)`, `Bytes (Write)`, `Operations (Read)`,
//! `Operations (Write)`), the counters `iostat` reads. Raw C entry points
//! of the IOKit and CoreFoundation frameworks resolved with `dlopen` (see
//! [`Api`]); no binding crate. Counters are cumulative per
//! boot; a driver that detaches lowers the sum, which the daemon's rate
//! reader treats as a reset. No path, name or identifier of a device is
//! read or kept.
use crate::DiskIoCounters;
use std::{
    ffi::{c_char, c_void, CStr},
    io,
};

type CFTypeRef = *const c_void;
type CFIndex = isize;
type CFTypeID = usize;
type IoObject = libc::mach_port_t;

/// `kIOMainPortDefault` (`MACH_PORT_NULL`).
const MAIN_PORT_DEFAULT: libc::mach_port_t = 0;
const NUMBER_SINT64: CFIndex = 4;
const STRING_ENCODING_UTF8: u32 = 0x0800_0100;

/// The IOKit and CoreFoundation entry points, resolved at run time.
///
/// The frameworks are opened with `dlopen` on the first read instead of
/// being linked: linking CoreFoundation runs its initializer in every
/// process that links `arc-platform`, including `arcctl`, and that
/// initializer adds `__CF_USER_TEXT_ENCODING` to the process environment,
/// which `arcctl exec` would then pass to the user's command. Only the
/// daemon's sampler reads disk counters, and the variable the initializer
/// adds there is removed again (see [`Api::load`]).
struct Api {
    service_matching: unsafe extern "C" fn(*const c_char) -> *mut c_void,
    matching_services: unsafe extern "C" fn(
        libc::mach_port_t,
        *const c_void,
        *mut IoObject,
    ) -> libc::kern_return_t,
    iterator_next: unsafe extern "C" fn(IoObject) -> IoObject,
    create_property: unsafe extern "C" fn(IoObject, CFTypeRef, CFTypeRef, u32) -> CFTypeRef,
    object_release: unsafe extern "C" fn(IoObject) -> libc::kern_return_t,
    string_create: unsafe extern "C" fn(CFTypeRef, *const c_char, u32) -> CFTypeRef,
    dictionary_value: unsafe extern "C" fn(CFTypeRef, CFTypeRef) -> CFTypeRef,
    number_value: unsafe extern "C" fn(CFTypeRef, CFIndex, *mut c_void) -> u8,
    type_id: unsafe extern "C" fn(CFTypeRef) -> CFTypeID,
    dictionary_type: unsafe extern "C" fn() -> CFTypeID,
    number_type: unsafe extern "C" fn() -> CFTypeID,
    release: unsafe extern "C" fn(CFTypeRef),
}

const ENCODING_VARIABLE: &str = "__CF_USER_TEXT_ENCODING";

impl Api {
    fn get() -> Option<&'static Self> {
        static API: std::sync::OnceLock<Option<Api>> = std::sync::OnceLock::new();
        API.get_or_init(Self::load).as_ref()
    }

    // Each transmute's target is the `Api` field it initializes.
    #[allow(clippy::missing_transmute_annotations)]
    fn load() -> Option<Self> {
        let before = std::env::var_os(ENCODING_VARIABLE).is_some();
        let open = |path: &CStr| {
            // SAFETY: a NUL-terminated system framework path; the handle is
            // kept for the life of the process (never closed).
            let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
            (!handle.is_null()).then_some(handle)
        };
        let core = open(c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation");
        let iokit = open(c"/System/Library/Frameworks/IOKit.framework/IOKit");
        if !before && std::env::var_os(ENCODING_VARIABLE).is_some() {
            // SAFETY: runs once, on the first disk read of the daemon's
            // sampler; std serializes its own environment access, and the
            // variable did not exist before this load, so no reader of this
            // process depends on it.
            unsafe { std::env::remove_var(ENCODING_VARIABLE) };
        }
        let (core, iokit) = (core?, iokit?);
        macro_rules! symbol {
            ($handle:expr, $name:literal) => {{
                // SAFETY: a live handle and a NUL-terminated symbol name.
                let address = unsafe { libc::dlsym($handle, $name.as_ptr()) };
                if address.is_null() {
                    return None;
                }
                // SAFETY: the SDK declares this symbol with exactly the
                // field's C signature.
                unsafe { std::mem::transmute::<*mut c_void, _>(address) }
            }};
        }
        Some(Self {
            service_matching: symbol!(iokit, c"IOServiceMatching"),
            matching_services: symbol!(iokit, c"IOServiceGetMatchingServices"),
            iterator_next: symbol!(iokit, c"IOIteratorNext"),
            create_property: symbol!(iokit, c"IORegistryEntryCreateCFProperty"),
            object_release: symbol!(iokit, c"IOObjectRelease"),
            string_create: symbol!(core, c"CFStringCreateWithCString"),
            dictionary_value: symbol!(core, c"CFDictionaryGetValue"),
            number_value: symbol!(core, c"CFNumberGetValue"),
            type_id: symbol!(core, c"CFGetTypeID"),
            dictionary_type: symbol!(core, c"CFDictionaryGetTypeID"),
            number_type: symbol!(core, c"CFNumberGetTypeID"),
            release: symbol!(core, c"CFRelease"),
        })
    }
}

/// One owned CoreFoundation reference, released on drop.
struct Owned(&'static Api, CFTypeRef);
impl Owned {
    fn string(api: &'static Api, text: &CStr) -> io::Result<Self> {
        // SAFETY: a NUL-terminated static string and the default allocator.
        let value =
            unsafe { (api.string_create)(std::ptr::null(), text.as_ptr(), STRING_ENCODING_UTF8) };
        (!value.is_null())
            .then_some(Self(api, value))
            .ok_or_else(|| io::Error::other("disk_io_string_failed"))
    }
}
impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: this reference was returned by a Create function in this pass.
        unsafe { (self.0.release)(self.1) };
    }
}

/// One owned IOKit object (iterator or registry entry), released on drop.
struct Object(&'static Api, IoObject);
impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: this object was returned to this pass with one reference.
        unsafe { (self.0.object_release)(self.1) };
    }
}

struct Keys {
    statistics: Owned,
    bytes_read: Owned,
    bytes_written: Owned,
    operations_read: Owned,
    operations_written: Owned,
}

impl Keys {
    fn new(api: &'static Api) -> io::Result<Self> {
        Ok(Self {
            statistics: Owned::string(api, c"Statistics")?,
            bytes_read: Owned::string(api, c"Bytes (Read)")?,
            bytes_written: Owned::string(api, c"Bytes (Write)")?,
            operations_read: Owned::string(api, c"Operations (Read)")?,
            operations_written: Owned::string(api, c"Operations (Write)")?,
        })
    }
}

/// A non-negative 64-bit number of `dictionary` under `key`, else `None`.
fn number(api: &Api, dictionary: CFTypeRef, key: &Owned) -> Option<u64> {
    // SAFETY: `dictionary` is a live CFDictionary; the returned value is
    // borrowed (Get rule) and only read while the dictionary is held.
    let value = unsafe { (api.dictionary_value)(dictionary, key.1) };
    // SAFETY: CFGetTypeID accepts any live CF object.
    if value.is_null() || unsafe { (api.type_id)(value) != (api.number_type)() } {
        return None;
    }
    let mut out: i64 = 0;
    // SAFETY: `value` is a CFNumber and `out` is writable SInt64 storage.
    let exact = unsafe { (api.number_value)(value, NUMBER_SINT64, (&mut out as *mut i64).cast()) };
    (exact != 0).then(|| u64::try_from(out).ok()).flatten()
}

/// The `Statistics` counters of one driver, if it publishes all four.
fn driver(api: &'static Api, entry: &Object, keys: &Keys) -> Option<DiskIoCounters> {
    // SAFETY: a live registry entry, a live CFString key, default allocator.
    let property =
        unsafe { (api.create_property)(entry.1, keys.statistics.1, std::ptr::null(), 0) };
    if property.is_null() {
        return None;
    }
    let property = Owned(api, property);
    // SAFETY: CFGetTypeID accepts any live CF object.
    if unsafe { (api.type_id)(property.1) != (api.dictionary_type)() } {
        return None;
    }
    Some(DiskIoCounters {
        bytes_read: number(api, property.1, &keys.bytes_read)?,
        bytes_written: number(api, property.1, &keys.bytes_written)?,
        operations_read: number(api, property.1, &keys.operations_read)?,
        operations_written: number(api, property.1, &keys.operations_written)?,
    })
}

/// The summed counters of every block storage driver of this host. No
/// driver with statistics, or frameworks that cannot be opened, is
/// `Unsupported`; an overflowing sum is a failure.
pub(super) fn read() -> io::Result<DiskIoCounters> {
    let api = Api::get().ok_or(io::ErrorKind::Unsupported)?;
    let keys = Keys::new(api)?;
    // SAFETY: a NUL-terminated class name; the returned dictionary is
    // consumed by IOServiceGetMatchingServices below.
    let matching = unsafe { (api.service_matching)(c"IOBlockStorageDriver".as_ptr()) };
    if matching.is_null() {
        return Err(io::Error::other("disk_io_matching_failed"));
    }
    let mut iterator: IoObject = 0;
    // SAFETY: `matching` is consumed (one reference) whatever the result;
    // `iterator` is writable storage for the returned object.
    super::mach_result(unsafe {
        (api.matching_services)(MAIN_PORT_DEFAULT, matching, &mut iterator)
    })?;
    let iterator = Object(api, iterator);
    let mut total: Option<DiskIoCounters> = None;
    loop {
        // SAFETY: a live iterator; a zero object ends the iteration.
        let entry = unsafe { (api.iterator_next)(iterator.1) };
        if entry == 0 {
            break;
        }
        let entry = Object(api, entry);
        let Some(counters) = driver(api, &entry, &keys) else {
            continue;
        };
        let sum = total.get_or_insert(DiskIoCounters {
            bytes_read: 0,
            bytes_written: 0,
            operations_read: 0,
            operations_written: 0,
        });
        let add = |a: u64, b: u64| {
            a.checked_add(b)
                .ok_or_else(|| io::Error::other("disk_io_overflow"))
        };
        sum.bytes_read = add(sum.bytes_read, counters.bytes_read)?;
        sum.bytes_written = add(sum.bytes_written, counters.bytes_written)?;
        sum.operations_read = add(sum.operations_read, counters.operations_read)?;
        sum.operations_written = add(sum.operations_written, counters.operations_written)?;
    }
    total.ok_or_else(|| io::ErrorKind::Unsupported.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// TRF-012: the native reader returns this host's block storage counters,
    /// and a second read after a synced write never moves any counter back.
    #[test]
    fn iokit_disk_io_counters_are_monotonic_across_two_reads_on_this_host() {
        let first = read().expect("IOBlockStorageDriver statistics on this host");
        assert!(
            first.bytes_read + first.bytes_written > 0
                && first.operations_read + first.operations_written > 0,
            "{first:?}"
        );
        let dir = std::env::temp_dir().join(format!("arc-disk-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("probe");
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(&vec![0x5a; 1 << 20]).unwrap();
        file.sync_all().unwrap();
        drop(file);
        let second = read().expect("a second read");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            second.bytes_read >= first.bytes_read,
            "{first:?} {second:?}"
        );
        assert!(
            second.bytes_written >= first.bytes_written,
            "{first:?} {second:?}"
        );
        assert!(
            second.operations_read >= first.operations_read,
            "{first:?} {second:?}"
        );
        assert!(
            second.operations_written >= first.operations_written,
            "{first:?} {second:?}"
        );
    }
}
