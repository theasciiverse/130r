//! The part of libudev that `gilrs` calls to find gamepads, with the library
//! loaded on first use. Without the library, or with one that lacks a
//! function, `udev_new` returns null: `gilrs` then reports an error and the
//! game runs without a gamepad.
#![cfg(target_os = "linux")]
#![allow(
    unsafe_code,
    reason = "libudev is a C library loaded at run time; every block carries a SAFETY comment"
)]
#![allow(
    non_camel_case_types,
    reason = "the names are those of the crate this one replaces"
)]
#![allow(
    clippy::missing_safety_doc,
    reason = "each function has the contract of the libudev function of its name"
)]

use std::ffi::{c_char, c_int, c_void};
use std::mem;
use std::ptr;
use std::sync::OnceLock;

macro_rules! handles {
    ($($name:ident)*) => {
        $(#[repr(C)]
        pub struct $name {
            _private: [u8; 0],
        })*
    };
}

handles!(udev udev_list_entry udev_device udev_monitor udev_enumerate);

/// Declares the table of library functions, its loader and one public
/// function for each entry. Only `udev_new` can run without the library: the
/// others take a handle that comes from it.
macro_rules! functions {
    ($(fn $name:ident($($arg:ident: $kind:ty),*) -> $result:ty;)*) => {
        struct Library {
            $($name: unsafe extern "C" fn($($kind),*) -> $result,)*
        }

        fn load() -> Option<Library> {
            // SAFETY: a constant, terminated name of a system library.
            let handle = unsafe { libc::dlopen(c"libudev.so.1".as_ptr(), libc::RTLD_NOW) };
            if handle.is_null() {
                return None;
            }
            Some(Library {
                $($name: {
                    // SAFETY: the library stays loaded and the name is terminated.
                    let address = unsafe {
                        libc::dlsym(handle, concat!(stringify!($name), "\0").as_ptr().cast())
                    };
                    if address.is_null() {
                        return None;
                    }
                    // SAFETY: the address is the function of that name, and the
                    // type is the one libudev.h gives it.
                    unsafe {
                        mem::transmute::<*mut c_void, unsafe extern "C" fn($($kind),*) -> $result>(
                            address,
                        )
                    }
                },)*
            })
        }

        $(pub unsafe fn $name($($arg: $kind),*) -> $result {
            let Some(library) = library() else {
                return Missing::MISSING;
            };
            // SAFETY: the caller keeps the contract of the C function.
            unsafe { (library.$name)($($arg),*) }
        })*
    };
}

/// What a function returns without the library.
trait Missing {
    const MISSING: Self;
}

impl<T> Missing for *mut T {
    const MISSING: Self = ptr::null_mut();
}

impl<T> Missing for *const T {
    const MISSING: Self = ptr::null();
}

impl Missing for c_int {
    const MISSING: Self = -1;
}

fn library() -> Option<&'static Library> {
    static LIBRARY: OnceLock<Option<Library>> = OnceLock::new();
    LIBRARY.get_or_init(load).as_ref()
}

functions! {
    fn udev_new() -> *mut udev;
    fn udev_ref(context: *mut udev) -> *mut udev;
    fn udev_unref(context: *mut udev) -> *mut udev;
    fn udev_list_entry_get_next(entry: *mut udev_list_entry) -> *mut udev_list_entry;
    fn udev_list_entry_get_name(entry: *mut udev_list_entry) -> *const c_char;
    fn udev_list_entry_get_value(entry: *mut udev_list_entry) -> *const c_char;
    fn udev_device_ref(device: *mut udev_device) -> *mut udev_device;
    fn udev_device_unref(device: *mut udev_device) -> *mut udev_device;
    fn udev_device_new_from_syspath(context: *mut udev, path: *const c_char) -> *mut udev_device;
    fn udev_device_get_syspath(device: *mut udev_device) -> *const c_char;
    fn udev_device_get_devnode(device: *mut udev_device) -> *const c_char;
    fn udev_device_get_action(device: *mut udev_device) -> *const c_char;
    fn udev_device_get_properties_list_entry(device: *mut udev_device) -> *mut udev_list_entry;
    fn udev_device_get_property_value(device: *mut udev_device, key: *const c_char) -> *const c_char;
    fn udev_monitor_unref(monitor: *mut udev_monitor) -> *mut udev_monitor;
    fn udev_monitor_new_from_netlink(context: *mut udev, name: *const c_char) -> *mut udev_monitor;
    fn udev_monitor_enable_receiving(monitor: *mut udev_monitor) -> c_int;
    fn udev_monitor_get_fd(monitor: *mut udev_monitor) -> c_int;
    fn udev_monitor_receive_device(monitor: *mut udev_monitor) -> *mut udev_device;
    fn udev_monitor_filter_add_match_subsystem_devtype(monitor: *mut udev_monitor, subsystem: *const c_char, devtype: *const c_char) -> c_int;
    fn udev_enumerate_new(context: *mut udev) -> *mut udev_enumerate;
    fn udev_enumerate_unref(enumerate: *mut udev_enumerate) -> *mut udev_enumerate;
    fn udev_enumerate_add_match_subsystem(enumerate: *mut udev_enumerate, subsystem: *const c_char) -> c_int;
    fn udev_enumerate_add_match_property(enumerate: *mut udev_enumerate, property: *const c_char, value: *const c_char) -> c_int;
    fn udev_enumerate_scan_devices(enumerate: *mut udev_enumerate) -> c_int;
    fn udev_enumerate_get_list_entry(enumerate: *mut udev_enumerate) -> *mut udev_list_entry;
}
