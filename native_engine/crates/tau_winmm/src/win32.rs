use std::mem::{size_of, MaybeUninit};

pub type Handle = isize;
pub const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;
pub const PAGE_READWRITE: u32 = 0x04;
pub const PAGE_EXECUTE_READ: u32 = 0x20;
pub const PAGE_EXECUTE_READWRITE: u32 = 0x40;
pub const MEM_COMMIT: u32 = 0x1000;
pub const MEM_RESERVE: u32 = 0x2000;
pub const MEM_RELEASE: u32 = 0x8000;
pub const MEM_IMAGE: u32 = 0x0100_0000;
pub const GET_MODULE_HANDLE_EX_FLAG_PIN: u32 = 0x1;
pub const GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS: u32 = 0x4;
pub const THREAD_ACCESS: u32 = 0x0002 | 0x0008 | 0x0800;
pub const STATUS_NO_MORE_ENTRIES: u32 = 0x8000_001a;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct MemoryBasicInformation {
    pub base_address: usize,
    pub allocation_base: usize,
    pub allocation_protect: u32,
    pub partition_id: u16,
    pub region_size: usize,
    pub state: u32,
    pub protect: u32,
    pub kind: u32,
}

// AMD64 CONTEXT, requesting only CONTEXT_CONTROL. GetThreadContext requires
// the full, 16-byte-aligned layout even when only RIP is consumed.
#[repr(C, align(16))]
pub struct ThreadContext {
    homes: [u64; 6],
    flags: u32,
    registers: [u8; 196],
    pub rip: usize,
    rest: [u8; 976],
}

impl ThreadContext {
    pub fn control() -> Self {
        Self {
            homes: [0; 6],
            flags: 0x0010_0001,
            registers: [0; 196],
            rip: 0,
            rest: [0; 976],
        }
    }
}

const _: () = {
    assert!(size_of::<MemoryBasicInformation>() == 48);
    assert!(size_of::<ThreadContext>() == 1232);
    assert!(std::mem::offset_of!(ThreadContext, rip) == 0xf8);
};

#[repr(C)]
pub struct RuntimeFunction {
    pub begin_address: u32,
    pub end_address: u32,
    pub unwind_data: u32,
}

#[link(name = "kernel32")]
extern "system" {
    pub fn GetSystemDirectoryW(buffer: *mut u16, size: u32) -> u32;
    pub fn LoadLibraryExW(name: *const u16, file: Handle, flags: u32) -> Handle;
    pub fn GetProcAddress(module: Handle, name: *const u8) -> usize;
    pub fn GetModuleHandleW(name: *const u16) -> Handle;
    pub fn GetModuleHandleExW(flags: u32, name: *const u16, module: *mut Handle) -> i32;
    pub fn GetLastError() -> u32;
    pub fn SetLastError(error: u32);
    pub fn GetCurrentProcess() -> Handle;
    pub fn GetCurrentThreadId() -> u32;
    pub fn GetThreadId(thread: Handle) -> u32;
    pub fn SuspendThread(thread: Handle) -> u32;
    pub fn ResumeThread(thread: Handle) -> u32;
    pub fn GetThreadContext(thread: Handle, context: *mut ThreadContext) -> i32;
    pub fn CloseHandle(handle: Handle) -> i32;
    pub fn ReadProcessMemory(
        process: Handle,
        address: usize,
        buffer: *mut u8,
        size: usize,
        read: *mut usize,
    ) -> i32;
    pub fn VirtualQuery(address: usize, info: *mut MemoryBasicInformation, size: usize) -> usize;
    pub fn VirtualAlloc(address: usize, size: usize, alloc_type: u32, protect: u32) -> usize;
    pub fn VirtualFree(address: usize, size: usize, free_type: u32) -> i32;
    pub fn VirtualProtect(address: usize, size: usize, protect: u32, old: *mut u32) -> i32;
    pub fn FlushInstructionCache(process: Handle, address: usize, size: usize) -> i32;
    pub fn QueryPerformanceCounter(counter: *mut i64) -> i32;
    pub fn QueryPerformanceFrequency(frequency: *mut i64) -> i32;
}

#[link(name = "ntdll")]
extern "system" {
    pub fn NtGetNextThread(
        process: Handle,
        previous: Handle,
        access: u32,
        attributes: u32,
        flags: u32,
        next: *mut Handle,
    ) -> u32;
    pub fn RtlAddFunctionTable(table: *mut RuntimeFunction, count: u32, base: u64) -> u8;
    pub fn RtlDeleteFunctionTable(table: *mut RuntimeFunction) -> u8;
}

extern "system" {
    fn tau_guard_call(
        function: usize,
        arg1: usize,
        arg2: usize,
        arg3: usize,
        result: *mut usize,
    ) -> i32;
}

pub unsafe fn guarded_call(function: usize, args: [usize; 3]) -> Option<usize> {
    let mut result = 0;
    (tau_guard_call(function, args[0], args[1], args[2], &mut result) != 0).then_some(result)
}

pub(crate) unsafe extern "system" fn tau_guard_filter(exception_pointers: *const *const u32) -> i32 {
    let code = **exception_pointers;
    i32::from(matches!(code, 0xc000_0005 | 0xc000_0006 | 0x8000_0001))
}

// Callers must choose types for which every bit pattern read is valid.
pub unsafe fn read<T: Copy>(address: usize) -> Option<T> {
    if address < 0x10000 || address.checked_add(size_of::<T>()).is_none() {
        return None;
    }
    let mut value = MaybeUninit::<T>::uninit();
    let mut read = 0;
    let ok = ReadProcessMemory(
        GetCurrentProcess(),
        address,
        value.as_mut_ptr().cast(),
        size_of::<T>(),
        &mut read,
    );
    (ok != 0 && read == size_of::<T>()).then(|| value.assume_init())
}

pub fn region(address: usize) -> Option<MemoryBasicInformation> {
    let mut info = MaybeUninit::uninit();
    let size = size_of::<MemoryBasicInformation>();
    let count = unsafe { VirtualQuery(address, info.as_mut_ptr(), size) };
    (count == size).then(|| unsafe { info.assume_init() })
}

pub fn flush(address: usize, size: usize) -> bool {
    unsafe { FlushInstructionCache(GetCurrentProcess(), address, size) != 0 }
}
