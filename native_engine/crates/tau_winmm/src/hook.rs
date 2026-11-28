use crate::{
    bridge::Bridge,
    config::Config,
    eu4_mem::{self, Image, Script, Variables},
    log::Log,
    win32 as win,
};
use core::{
    ptr,
    sync::atomic::{AtomicUsize, Ordering},
};
use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    path::Path,
    sync::{Mutex, OnceLock},
};
use tau_bridge_api::EngineMode;

const SIGNATURE_RVA: usize = 0x0A131C;
const SIGNATURE: [u8; 20] = [
    0x48, 0x89, 0x1C, 0x24, 0x48, 0x8B, 0x98, 0xA8, 0x1C, 0x00, 0x00, 0x48, 0x8B, 0x05, 0xA2, 0xC5,
    0x29, 0x02, 0x48, 0x8B,
];
const EXECUTE_RVA: usize = 0x6AE3F0;
const PROLOGUE: [u8; 26] = [
    0x48, 0x89, 0x5C, 0x24, 0x10, 0x48, 0x89, 0x7C, 0x24, 0x18, 0x55, 0x48, 0x8D, 0xAC, 0x24, 0x40,
    0xFC, 0xFF, 0xFF, 0x48, 0x81, 0xEC, 0xC0, 0x04, 0x00, 0x00,
];
const JUMP_LEN: usize = 14;
const TRAMPOLINE_LEN: usize = PROLOGUE.len() + JUMP_LEN;
const UNWIND_OFFSET: usize = TRAMPOLINE_LEN;
const TABLE_OFFSET: usize = 64;

// The original function's verified unwind codes describe the copied
// prologue. Its C++ exception handler applies only inside the original image.
const UNWIND_INFO: [u8; 20] = [
    0x01, 0x1A, 0x07, 0x00, 0x1A, 0x74, 0x9C, 0x00, 0x1A, 0x34, 0x9B, 0x00, 0x1A, 0x01, 0x98, 0x00,
    0x0B, 0x50, 0x00, 0x00,
];

static BRIDGE: OnceLock<Mutex<Bridge>> = OnceLock::new();

pub(crate) static TAU_TRAMPOLINE: AtomicUsize = AtomicUsize::new(0);

extern "system" {
    fn tau_execute_hook(this: *mut u8, scope: *mut u8, arg3: u32);
}

pub(crate) fn defer_install() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    if !exe
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("eu4.exe"))
    {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("tau-native-init".into())
        .spawn(move || {
            let _ = catch_unwind(|| {
                if let Some(directory) = exe.parent() {
                    install(directory);
                }
            });
        });
}

fn install(directory: &Path) {
    let config = match Config::load(directory) {
        Ok(config) => config,
        Err(error) => {
            Log::open(directory, true).line(format_args!("PASS-THROUGH: {error}"));
            return;
        }
    };
    if !config.enabled || config.engine.mode == EngineMode::Disabled {
        return;
    }
    let mut log = Log::open(directory, config.engine.log_perf);
    if !cfg!(panic = "unwind") {
        log.line(format_args!("PASS-THROUGH: bridge requires panic=unwind"));
        return;
    }
    let Some((image, execute, variables)) = validated_image() else {
        log.line(format_args!("PASS-THROUGH: EU4 ABI gate did not match"));
        return;
    };
    let bridge = Bridge::new(image, variables, config, log);
    if BRIDGE.set(Mutex::new(bridge)).is_err() {
        return;
    }
    let result = pin().and_then(|()| patch(execute));
    if let Some(mut bridge) = BRIDGE.get().and_then(|lock| lock.lock().ok()) {
        match result {
            Ok(()) => bridge
                .log
                .line(format_args!("HOOK installed at EU4+0x{EXECUTE_RVA:X}")),
            Err(error) => bridge.log.line(format_args!("PASS-THROUGH: {error}")),
        }
    }
}

fn validated_image() -> Option<(Image, usize, Variables)> {
    let image = Image::current()?;
    let signature_address = image.code(SIGNATURE_RVA, SIGNATURE.len())?;
    let execute = image.code(EXECUTE_RVA, PROLOGUE.len())?;
    if !signature_matches(&unsafe { win::read::<[u8; SIGNATURE.len()]>(signature_address)? })
        || unsafe { win::read::<[u8; PROLOGUE.len()]>(execute)? } != PROLOGUE
    {
        return None;
    }
    let variables = Variables::new(&image)?;
    Some((image, execute, variables))
}

fn signature_matches(actual: &[u8]) -> bool {
    actual.len() == SIGNATURE.len()
        && actual[..14] == SIGNATURE[..14]
        && actual[18..] == SIGNATURE[18..]
}

fn pin() -> Result<(), &'static str> {
    let mut module = 0;
    let pinned = unsafe {
        win::GetModuleHandleExW(
            win::GET_MODULE_HANDLE_EX_FLAG_PIN | win::GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            tau_execute_hook as *const () as *const u16,
            &mut module,
        )
    };
    (pinned != 0).then_some(()).ok_or("could not pin proxy DLL")
}

fn jump(destination: usize) -> [u8; JUMP_LEN] {
    let mut bytes = [0; JUMP_LEN];
    bytes[..2].copy_from_slice(&[0xFF, 0x25]);
    bytes[6..].copy_from_slice(&destination.to_le_bytes());
    bytes
}

fn trampoline_bytes(execute: usize) -> [u8; TRAMPOLINE_LEN] {
    let mut bytes = [0; TRAMPOLINE_LEN];
    bytes[..PROLOGUE.len()].copy_from_slice(&PROLOGUE);
    bytes[PROLOGUE.len()..].copy_from_slice(&jump(execute + PROLOGUE.len()));
    bytes
}

struct Trampoline {
    base: usize,
    registered: bool,
}

impl Trampoline {
    fn new(execute: usize) -> Result<Self, &'static str> {
        let base = unsafe {
            win::VirtualAlloc(
                0,
                4096,
                win::MEM_RESERVE | win::MEM_COMMIT,
                win::PAGE_READWRITE,
            )
        };
        if base == 0 {
            return Err("could not allocate trampoline");
        }
        let mut trampoline = Self {
            base,
            registered: false,
        };
        let bytes = trampoline_bytes(execute);
        let mut old = 0;
        unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), base as *mut u8, bytes.len());
            ptr::copy_nonoverlapping(
                UNWIND_INFO.as_ptr(),
                (base + UNWIND_OFFSET) as *mut u8,
                UNWIND_INFO.len(),
            );
            trampoline.table().write(win::RuntimeFunction {
                begin_address: 0,
                end_address: TRAMPOLINE_LEN as u32,
                unwind_data: UNWIND_OFFSET as u32,
            });
            if win::VirtualProtect(base, 4096, win::PAGE_EXECUTE_READ, &mut old) == 0
                || !win::flush(base, TRAMPOLINE_LEN)
                || win::RtlAddFunctionTable(trampoline.table(), 1, base as u64) == 0
            {
                return Err("could not publish trampoline unwind metadata or RX code");
            }
        }
        trampoline.registered = true;
        Ok(trampoline)
    }

    fn table(&self) -> *mut win::RuntimeFunction {
        (self.base + TABLE_OFFSET) as *mut win::RuntimeFunction
    }
}

impl Drop for Trampoline {
    fn drop(&mut self) {
        unsafe {
            if !self.registered || win::RtlDeleteFunctionTable(self.table()) != 0 {
                win::VirtualFree(self.base, 0, win::MEM_RELEASE);
            }
        }
    }
}

fn patch(execute: usize) -> Result<(), &'static str> {
    let trampoline = Trampoline::new(execute)?;
    let replacement = jump(tau_execute_hook as *const () as usize);
    let threads = freeze_threads(execute)?;
    let mut old = 0;
    let mut ignored = 0;
    unsafe {
        // Commit only while the other threads are stopped and no instruction
        // pointer is in the bytes shared by the detour and trampoline.
        if win::read::<[u8; PROLOGUE.len()]>(execute) != Some(PROLOGUE) {
            return Err("execute prologue changed before patch");
        }
        if win::VirtualProtect(execute, JUMP_LEN, win::PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return Err("could not make execute prologue writable");
        }
        TAU_TRAMPOLINE.store(trampoline.base, Ordering::Release);
        ptr::copy_nonoverlapping(replacement.as_ptr(), execute as *mut u8, JUMP_LEN);
        if !win::flush(execute, JUMP_LEN)
            || win::VirtualProtect(execute, JUMP_LEN, old, &mut ignored) == 0
        {
            ptr::copy_nonoverlapping(PROLOGUE.as_ptr(), execute as *mut u8, JUMP_LEN);
            let flushed = win::flush(execute, JUMP_LEN);
            let protected = win::VirtualProtect(execute, JUMP_LEN, old, &mut ignored) != 0;
            if !flushed || !protected {
                // Keep the trampoline alive if the CPU may still observe a
                // stale jump after a failed instruction-cache flush.
                std::mem::forget(trampoline);
                return Err("execute bytes restored; could not restore cache or protection");
            }
            TAU_TRAMPOLINE.store(0, Ordering::Release);
            return Err("execute patch rolled back after Win32 failure");
        }
    }
    std::mem::forget(trampoline); // lifetime of the pinned module
    drop(threads);
    Ok(())
}

struct Thread {
    handle: win::Handle,
    id: u32,
    suspended: bool,
}

impl Drop for Thread {
    fn drop(&mut self) {
        unsafe {
            if self.suspended {
                win::ResumeThread(self.handle);
            }
            win::CloseHandle(self.handle);
        }
    }
}

fn next_thread(previous: win::Handle) -> Result<Option<Thread>, &'static str> {
    let mut next = 0;
    let status = unsafe {
        win::NtGetNextThread(
            win::GetCurrentProcess(),
            previous,
            win::THREAD_ACCESS,
            0,
            0,
            &mut next,
        )
    };
    match status {
        0 => {
            let thread = Thread {
                handle: next,
                id: unsafe { win::GetThreadId(next) },
                suspended: false,
            };
            if thread.id == 0 {
                Err("could not identify a process thread")
            } else {
                Ok(Some(thread))
            }
        }
        win::STATUS_NO_MORE_ENTRIES => Ok(None),
        _ => Err("could not enumerate process threads"),
    }
}

fn freeze_threads(execute: usize) -> Result<Vec<Thread>, &'static str> {
    let current = unsafe { win::GetCurrentThreadId() };
    let mut threads = Vec::new();
    while let Some(thread) = next_thread(threads.last().map_or(0, |thread: &Thread| thread.handle))?
    {
        threads.push(thread);
    }
    // No allocation, logging, or Rust synchronization until the guard drops.
    for thread in &mut threads {
        if thread.id == current {
            continue;
        }
        if unsafe { win::SuspendThread(thread.handle) } == u32::MAX {
            return Err("could not suspend a process thread");
        }
        thread.suspended = true;
        let mut context = win::ThreadContext::control();
        if unsafe { win::GetThreadContext(thread.handle, &mut context) } == 0
            || (execute..execute + PROLOGUE.len()).contains(&context.rip)
        {
            return Err("execute prologue could be in use");
        }
    }
    let mut previous = None;
    while let Some(thread) =
        next_thread(previous.as_ref().map_or(0, |thread: &Thread| thread.handle))?
    {
        if !threads.iter().any(|old| old.id == thread.id) {
            return Err("process thread list changed while preparing patch");
        }
        previous = Some(thread);
    }
    Ok(threads)
}

pub(crate) extern "system" fn tau_dispatch_rpc(object: usize, scope: usize) -> i32 {
    let last_error = unsafe { win::GetLastError() };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let mut buffer = [0; eu4_mem::MAX_RPC_BYTES];
        let script = eu4_mem::script(object, &mut buffer);
        if matches!(script, Script::PassThrough) {
            return 0;
        }
        if let Some(mut bridge) = BRIDGE.get().and_then(|bridge| bridge.try_lock().ok()) {
            match script {
                Script::Tau(raw) => bridge.dispatch(raw, scope),
                Script::InvalidTau => bridge
                    .log
                    .line(format_args!("NACK unreadable or oversized TAU RPC")),
                Script::Unreadable => bridge.log.line(format_args!("NACK unreadable CLogEffect")),
                Script::PassThrough => {}
            }
        }
        1
    }))
    .unwrap_or(1);
    unsafe { win::SetLastError(last_error) };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signature_masks_only_the_displacement() {
        let mut bytes = SIGNATURE;
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte ^= 0xff;
            assert_eq!(
                signature_matches(&{
                    let mut single_change = SIGNATURE;
                    single_change[index] = *byte;
                    single_change
                }),
                (14..18).contains(&index)
            );
        }
        assert!(!signature_matches(&SIGNATURE[..19]));
    }

    #[test]
    fn trampoline_contains_full_prologue_and_absolute_return() {
        let target = 0x1_406a_e3f0;
        let code = trampoline_bytes(target);
        assert_eq!(&code[..26], &PROLOGUE);
        assert_eq!(&code[26..32], &[0xff, 0x25, 0, 0, 0, 0]);
        assert_eq!(
            usize::from_le_bytes(code[32..].try_into().unwrap()),
            target + 26
        );
        assert!(Trampoline::new(target).is_ok());
    }
}
