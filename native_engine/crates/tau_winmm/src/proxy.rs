use crate::{hook, win32 as win};
use core::{
    arch::global_asm,
    sync::atomic::{AtomicUsize, Ordering},
};
use std::{os::windows::ffi::OsStrExt, path::Path, sync::OnceLock};

include!(concat!(env!("OUT_DIR"), "/exports.rs"));
global_asm!(include_str!(concat!(env!("OUT_DIR"), "/exports.s")));

const ORDINAL_SLOT: usize = EXPORTS.len();
const SLOT_COUNT: usize = EXPORTS.len() + 1;

extern "C" {
    // COFF address relocations initialize the atomic words to their cold stubs.
    static tau_winmm_slots: [AtomicUsize; SLOT_COUNT];
}

static RESOLVED: OnceLock<Option<[usize; SLOT_COUNT]>> = OnceLock::new();

fn resolve() -> Option<[usize; SLOT_COUNT]> {
    let mut path = [0u16; 32768];
    let len = unsafe { win::GetSystemDirectoryW(path.as_mut_ptr(), path.len() as u32) } as usize;
    if len == 0 || len >= path.len() {
        return None;
    }
    let dll = Path::new(r"\winmm.dll")
        .as_os_str()
        .encode_wide()
        .chain(Some(0));
    for (slot, unit) in path.get_mut(len..)?.iter_mut().zip(dll) {
        *slot = unit;
    }
    if len + 11 > path.len() {
        return None;
    }

    let module =
        unsafe { win::LoadLibraryExW(path.as_ptr(), 0, win::LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if module == 0 {
        return None;
    }

    let mut addresses = [0; SLOT_COUNT];
    for (slot, name) in EXPORTS.iter().enumerate() {
        addresses[slot] = unsafe { win::GetProcAddress(module, name.as_ptr()) };
    }
    addresses[ORDINAL_SLOT] = unsafe { win::GetProcAddress(module, 2usize as *const u8) };
    Some(addresses)
}

pub(crate) extern "system" fn tau_winmm_resolve(slot: usize) -> usize {
    let last_error = unsafe { win::GetLastError() };
    let address = std::panic::catch_unwind(|| {
        let Some(addresses) = RESOLVED.get_or_init(|| {
            let addresses = resolve()?;
            // Queue bridge initialization before publishing the fast paths. The
            // worker runs outside DllMain and cannot stall a WinMM caller.
            if addresses.iter().all(|address| *address != 0) {
                hook::defer_install();
            }
            for (entry, &address) in unsafe { &tau_winmm_slots }.iter().zip(&addresses) {
                if address != 0 {
                    entry.store(address, Ordering::Release);
                }
            }
            Some(addresses)
        }) else {
            return 0;
        };
        addresses.get(slot).copied().unwrap_or(0)
    })
    .unwrap_or(0);
    unsafe { win::SetLastError(last_error) };
    address
}
