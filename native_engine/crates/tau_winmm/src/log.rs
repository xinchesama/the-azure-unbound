use crate::win32 as win;
use std::{
    fmt,
    fs::{File, OpenOptions},
    io::Write,
    path::Path,
};

pub(crate) struct Log(Option<File>);

impl Log {
    pub fn open(directory: &Path, enabled: bool) -> Self {
        Self(
            enabled
                .then(|| {
                    OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(directory.join("tau_native.log"))
                        .ok()
                })
                .flatten(),
        )
    }

    pub fn line(&mut self, message: fmt::Arguments<'_>) {
        if let Some(file) = &mut self.0 {
            let _ = writeln!(file, "{message}");
        }
    }
}

pub(crate) struct Clock(i64);

impl Clock {
    pub fn new() -> Self {
        let mut frequency = 0;
        unsafe { win::QueryPerformanceFrequency(&mut frequency) };
        Self(frequency)
    }

    pub fn stamp(&self) -> i64 {
        let mut ticks = 0;
        unsafe { win::QueryPerformanceCounter(&mut ticks) };
        ticks
    }

    pub fn us(&self, start: i64, end: i64) -> u64 {
        if self.0 <= 0 {
            return 0;
        }
        let ticks = i128::from(end.saturating_sub(start).max(0));
        (ticks * 1_000_000 / i128::from(self.0)).min(i128::from(u64::MAX)) as u64
    }
}
