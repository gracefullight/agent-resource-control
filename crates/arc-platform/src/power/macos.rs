//! The macOS power reader (NFR-028). Raw C entry points resolved with
//! `dlopen`, exactly like `macos/disk_io.rs`: linking CoreFoundation or
//! Foundation would run their initializers in every process that links
//! `arc-platform` (`arcctl` included) and add `__CF_USER_TEXT_ENCODING` to
//! the environment `arcctl exec` passes on. No binding crate.
//!
//! Documented APIs only:
//! - IOKit power sources: `IOPSCopyPowerSourcesInfo`
//!   (<https://developer.apple.com/documentation/iokit/1523839-iopscopypowersourcesinfo>,
//!   released by the caller), `IOPSGetProvidingPowerSourceType`
//!   (<https://developer.apple.com/documentation/iokit/1523844-iopsgetprovidingpowersourcetype>:
//!   "AC Power", "Battery Power" or "UPS Power"), `IOPSCopyPowerSourcesList`
//!   (<https://developer.apple.com/documentation/iokit/1523856-iopscopypowersourceslist>,
//!   released by the caller) and `IOPSGetPowerSourceDescription`
//!   (<https://developer.apple.com/documentation/iokit/1523867-iopsgetpowersourcedescription>,
//!   not released), with the `IOPSKeys.h` keys `Type` = `InternalBattery`,
//!   `Current Capacity` and `Max Capacity`
//!   (<https://developer.apple.com/documentation/iokit/iopskeys_h>).
//! - `NSProcessInfo.isLowPowerModeEnabled` (macOS 12+) and
//!   `NSProcessInfo.thermalState` (nominal, fair, serious, critical)
//!   (<https://developer.apple.com/documentation/foundation/processinfo>),
//!   sent through the Objective-C runtime (`objc_msgSend`). A runtime
//!   without the Low Power Mode selector reports it `Unsupported`.
//!
//! A host without an internal battery has no level (`None`), never `0`.
use super::{LowPowerMode, PowerReading, Source, Thermal};
use std::ffi::{c_char, c_void, CStr};

type CFTypeRef = *const c_void;
type CFIndex = isize;
type CFTypeID = usize;
type Id = *mut c_void;
type Sel = *const c_void;

const NUMBER_SINT64: CFIndex = 4;
const STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const ENCODING_VARIABLE: &str = "__CF_USER_TEXT_ENCODING";

struct Api {
    info: unsafe extern "C" fn() -> CFTypeRef,
    providing: unsafe extern "C" fn(CFTypeRef) -> CFTypeRef,
    list: unsafe extern "C" fn(CFTypeRef) -> CFTypeRef,
    description: unsafe extern "C" fn(CFTypeRef, CFTypeRef) -> CFTypeRef,
    array_count: unsafe extern "C" fn(CFTypeRef) -> CFIndex,
    array_value: unsafe extern "C" fn(CFTypeRef, CFIndex) -> CFTypeRef,
    dictionary_value: unsafe extern "C" fn(CFTypeRef, CFTypeRef) -> CFTypeRef,
    string_create: unsafe extern "C" fn(CFTypeRef, *const c_char, u32) -> CFTypeRef,
    string_text: unsafe extern "C" fn(CFTypeRef, *mut c_char, CFIndex, u32) -> u8,
    number_value: unsafe extern "C" fn(CFTypeRef, CFIndex, *mut c_void) -> u8,
    type_id: unsafe extern "C" fn(CFTypeRef) -> CFTypeID,
    string_type: unsafe extern "C" fn() -> CFTypeID,
    number_type: unsafe extern "C" fn() -> CFTypeID,
    dictionary_type: unsafe extern "C" fn() -> CFTypeID,
    release: unsafe extern "C" fn(CFTypeRef),
    /// The Objective-C runtime; `None` when Foundation could not be loaded.
    objc: Option<Objc>,
}

struct Objc {
    get_class: unsafe extern "C" fn(*const c_char) -> Id,
    register: unsafe extern "C" fn(*const c_char) -> Sel,
    instance_method: unsafe extern "C" fn(Id, Sel) -> *const c_void,
    /// `objc_msgSend`, cast to each call's exact signature before use.
    send: *mut c_void,
}

// SAFETY: every field is an immutable process-lifetime C entry point.
unsafe impl Send for Api {}
unsafe impl Sync for Api {}

fn open(path: &CStr) -> Option<*mut c_void> {
    // SAFETY: a NUL-terminated system path; the handle is kept for the life
    // of the process (never closed).
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
    (!handle.is_null()).then_some(handle)
}

impl Api {
    fn get() -> Option<&'static Self> {
        static API: std::sync::OnceLock<Option<Api>> = std::sync::OnceLock::new();
        API.get_or_init(Self::load).as_ref()
    }

    // Each transmute's target is the field it initializes.
    #[allow(clippy::missing_transmute_annotations)]
    fn load() -> Option<Self> {
        let before = std::env::var_os(ENCODING_VARIABLE).is_some();
        let core = open(c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation");
        let iokit = open(c"/System/Library/Frameworks/IOKit.framework/IOKit");
        // Foundation registers NSProcessInfo with the runtime.
        let foundation = open(c"/System/Library/Frameworks/Foundation.framework/Foundation");
        let runtime = open(c"/usr/lib/libobjc.A.dylib");
        if !before && std::env::var_os(ENCODING_VARIABLE).is_some() {
            // SAFETY: as in `macos/disk_io.rs`: runs once on the daemon
            // sampler's first power read; the variable did not exist before
            // this load, so no reader of this process depends on it.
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
        let objc = (|| {
            foundation?;
            let runtime = runtime?;
            Some(Objc {
                get_class: symbol!(runtime, c"objc_getClass"),
                register: symbol!(runtime, c"sel_registerName"),
                instance_method: symbol!(runtime, c"class_getInstanceMethod"),
                // SAFETY: a live handle and a NUL-terminated symbol name.
                send: Some(unsafe { libc::dlsym(runtime, c"objc_msgSend".as_ptr()) })
                    .filter(|address| !address.is_null())?,
            })
        })();
        Some(Self {
            info: symbol!(iokit, c"IOPSCopyPowerSourcesInfo"),
            providing: symbol!(iokit, c"IOPSGetProvidingPowerSourceType"),
            list: symbol!(iokit, c"IOPSCopyPowerSourcesList"),
            description: symbol!(iokit, c"IOPSGetPowerSourceDescription"),
            array_count: symbol!(core, c"CFArrayGetCount"),
            array_value: symbol!(core, c"CFArrayGetValueAtIndex"),
            dictionary_value: symbol!(core, c"CFDictionaryGetValue"),
            string_create: symbol!(core, c"CFStringCreateWithCString"),
            string_text: symbol!(core, c"CFStringGetCString"),
            number_value: symbol!(core, c"CFNumberGetValue"),
            type_id: symbol!(core, c"CFGetTypeID"),
            string_type: symbol!(core, c"CFStringGetTypeID"),
            number_type: symbol!(core, c"CFNumberGetTypeID"),
            dictionary_type: symbol!(core, c"CFDictionaryGetTypeID"),
            release: symbol!(core, c"CFRelease"),
            objc,
        })
    }

    fn is(&self, value: CFTypeRef, kind: unsafe extern "C" fn() -> CFTypeID) -> bool {
        // SAFETY: a non-null CF object; the type functions take no input.
        !value.is_null() && unsafe { (self.type_id)(value) == kind() }
    }

    /// A short CFString's UTF-8 text.
    fn text(&self, value: CFTypeRef) -> Option<String> {
        if !self.is(value, self.string_type) {
            return None;
        }
        let mut buffer = [0 as c_char; 64];
        // SAFETY: a CFString and a buffer of the given length.
        let ok = unsafe {
            (self.string_text)(
                value,
                buffer.as_mut_ptr(),
                buffer.len() as CFIndex,
                STRING_ENCODING_UTF8,
            )
        };
        // SAFETY: CFStringGetCString NUL-terminated the buffer on success.
        (ok != 0).then(|| {
            unsafe { CStr::from_ptr(buffer.as_ptr()) }
                .to_string_lossy()
                .into()
        })
    }

    fn number(&self, dictionary: CFTypeRef, key: &CStr) -> Option<i64> {
        let key = Owned::string(self, key)?;
        // SAFETY: a CFDictionary and a live CFString key; the value is not owned.
        let value = unsafe { (self.dictionary_value)(dictionary, key.1) };
        if !self.is(value, self.number_type) {
            return None;
        }
        let mut number = 0i64;
        // SAFETY: a CFNumber and storage for a 64-bit signed integer.
        let ok = unsafe { (self.number_value)(value, NUMBER_SINT64, (&raw mut number).cast()) };
        (ok != 0).then_some(number)
    }

    fn string_value(&self, dictionary: CFTypeRef, key: &CStr) -> Option<String> {
        let key = Owned::string(self, key)?;
        // SAFETY: a CFDictionary and a live CFString key; the value is not owned.
        self.text(unsafe { (self.dictionary_value)(dictionary, key.1) })
    }
}

/// One owned CoreFoundation reference, released on drop.
struct Owned<'a>(&'a Api, CFTypeRef);
impl<'a> Owned<'a> {
    fn new(api: &'a Api, value: CFTypeRef) -> Option<Self> {
        (!value.is_null()).then_some(Self(api, value))
    }
    fn string(api: &'a Api, text: &CStr) -> Option<Self> {
        // SAFETY: a NUL-terminated string and the default allocator.
        Self::new(api, unsafe {
            (api.string_create)(std::ptr::null(), text.as_ptr(), STRING_ENCODING_UTF8)
        })
    }
}
impl Drop for Owned<'_> {
    fn drop(&mut self) {
        // SAFETY: returned by a Copy/Create function in this pass.
        unsafe { (self.0.release)(self.1) };
    }
}

pub(super) fn read() -> PowerReading {
    let Some(api) = Api::get() else {
        return PowerReading::UNSUPPORTED;
    };
    let (source, battery_percent) = power_sources(api);
    let (low_power_mode, thermal) = process_info(api);
    PowerReading {
        source,
        // A level only accompanies a known source.
        battery_percent: battery_percent.filter(|_| source != Source::Unsupported),
        low_power_mode,
        thermal,
    }
}

fn power_sources(api: &Api) -> (Source, Option<u8>) {
    // SAFETY: no input; the blob is owned and released on drop.
    let Some(info) = Owned::new(api, unsafe { (api.info)() }) else {
        return (Source::Unsupported, None);
    };
    // SAFETY: a live power-source blob; the returned string is not owned.
    let source = match api.text(unsafe { (api.providing)(info.1) }).as_deref() {
        Some("AC Power") => Source::Ac,
        // A UPS supplies the host from its own battery.
        Some("Battery Power" | "UPS Power") => Source::Battery,
        _ => Source::Unsupported,
    };
    // SAFETY: a live blob; the array is owned and released on drop.
    let Some(list) = Owned::new(api, unsafe { (api.list)(info.1) }) else {
        return (source, None);
    };
    // SAFETY: a live CFArray.
    let count = unsafe { (api.array_count)(list.1) };
    let percent = (0..count.clamp(0, 16)).find_map(|index| {
        // SAFETY: an index below the array's count; values are not owned.
        let entry = unsafe { (api.array_value)(list.1, index) };
        // SAFETY: the blob and one of its sources; the dictionary is not owned.
        let description = unsafe { (api.description)(info.1, entry) };
        if !api.is(description, api.dictionary_type)
            || api.string_value(description, c"Type").as_deref() != Some("InternalBattery")
        {
            return None;
        }
        let current = api.number(description, c"Current Capacity")?;
        let max = api.number(description, c"Max Capacity")?;
        (max > 0 && (0..=max).contains(&current)).then(|| ((current * 100 + max / 2) / max) as u8)
    });
    (source, percent)
}

fn process_info(api: &Api) -> (LowPowerMode, Thermal) {
    let unsupported = (LowPowerMode::Unsupported, Thermal::Unsupported);
    let Some(objc) = &api.objc else {
        return unsupported;
    };
    // SAFETY: NUL-terminated class and selector names registered by
    // Foundation; `objc_msgSend` is cast to each method's exact signature:
    // `+[NSProcessInfo processInfo]` returns the shared instance (not
    // owned), `isLowPowerModeEnabled` a BOOL and `thermalState` an NSInteger.
    unsafe {
        let class = (objc.get_class)(c"NSProcessInfo".as_ptr());
        if class.is_null() {
            return unsupported;
        }
        let object: unsafe extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc.send);
        let flag: unsafe extern "C" fn(Id, Sel) -> u8 = std::mem::transmute(objc.send);
        let integer: unsafe extern "C" fn(Id, Sel) -> isize = std::mem::transmute(objc.send);
        let shared = object(class, (objc.register)(c"processInfo".as_ptr()));
        if shared.is_null() {
            return unsupported;
        }
        let low_power = (objc.register)(c"isLowPowerModeEnabled".as_ptr());
        let low_power_mode = if (objc.instance_method)(class, low_power).is_null() {
            LowPowerMode::Unsupported
        } else if flag(shared, low_power) != 0 {
            LowPowerMode::On
        } else {
            LowPowerMode::Off
        };
        let thermal_state = (objc.register)(c"thermalState".as_ptr());
        let thermal = if (objc.instance_method)(class, thermal_state).is_null() {
            Thermal::Unsupported
        } else {
            match integer(shared, thermal_state) {
                0 => Thermal::Nominal,
                1 => Thermal::Moderate,
                2 => Thermal::Serious,
                3 => Thermal::Critical,
                _ => Thermal::Unsupported,
            }
        };
        (low_power_mode, thermal)
    }
}
