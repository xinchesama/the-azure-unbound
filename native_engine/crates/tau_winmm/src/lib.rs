//! WinMM compatibility proxy and native bridge for EU4 1.37.5.0.

#[cfg(not(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc")))]
compile_error!("tau_winmm requires x86_64-pc-windows-msvc");

#[cfg(all(target_os = "windows", target_arch = "x86_64", target_env = "msvc"))]
mod native {
    core::arch::global_asm!(
        include_str!("x64.s"),
        resolve = sym crate::proxy::tau_winmm_resolve,
        filter = sym crate::win32::tau_guard_filter,
        dispatch = sym crate::hook::tau_dispatch_rpc,
        trampoline = sym crate::hook::TAU_TRAMPOLINE,
    );
}

mod bridge;
mod config;
mod eu4_mem;
mod hook;
mod log;
mod proxy;
mod win32;
