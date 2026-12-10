//! Miscellaneous utility functions to use across modules

use alloc::format;
use alloc::string::String;

#[cfg(feature = "uefi")]
use core::prelude::rust_2021::derive;

#[cfg(feature = "uefi")]
use alloc::sync::Arc;
#[cfg(feature = "uefi")]
use spin::{Mutex, MutexGuard};
#[cfg(not(feature = "uefi"))]
use std::sync::{Arc, Mutex, MutexGuard};

use core::time::Duration;

use crate::smbios;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Platform {
    /// Framework Laptop 12 - Intel 13th Gen, Codenamed RaptorLake
    Laptop12IntelGen13,
    /// Framework Laptop 12 - Intel Core 3, Codenamed WildcatLake
    Laptop12IntelCore3,
    /// Framework Laptop 13 - Intel 11th Gen, Codenamed TigerLake
    Laptop13IntelGen11,
    /// Framework Laptop 13 - Intel 12th Gen, Codenamed AlderLake
    Laptop13IntelGen12,
    /// Framework Laptop 13 - Intel 13th Gen, Codenamed RaptorLake
    Laptop13IntelGen13,
    /// Framework Laptop 13 - Intel Core Ultra Series 1, Codenamed MeteorLake
    Laptop13IntelCoreUltra1,
    /// Framework Laptop 13 - Intel Core Ultra Series 3, Codenamed PantherLake
    Laptop13IntelCoreUltra3,
    /// Framework Laptop 13 - AMD Ryzen 7080 Series
    Laptop13Amd7080,
    /// Framework Laptop 13 - AMD Ryzen AI 300 Series
    Laptop13AmdAi300,
    /// Framework Laptop 16 - AMD Ryzen 7080 Series
    Laptop16Amd7080,
    /// Framework Laptop 16 - AMD Ryzen AI 300 Series
    Laptop16AmdAi300,
    /// Framework Desktop - AMD Ryzen AI Max 300
    DesktopAmdAiMax300,
    /// Framework Desktop - AMD Ryzen AI Max 400
    DesktopAmdAiMax400,
    /// Generic Framework device
    /// pd_addrs, pd_ports
    GenericFramework((u16, u16, u16), (u8, u8, u8)),
    UnknownSystem,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum PlatformFamily {
    Framework12,
    Framework13,
    Framework16,
    FrameworkDesktop,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum CpuVendor {
    Intel,
    Amd,
}

impl Platform {
    pub fn which_cpu_vendor(self) -> Option<CpuVendor> {
        match self {
            Platform::Laptop12IntelGen13
            | Platform::Laptop12IntelCore3
            | Platform::Laptop13IntelGen11
            | Platform::Laptop13IntelGen12
            | Platform::Laptop13IntelGen13
            | Platform::Laptop13IntelCoreUltra1
            | Platform::Laptop13IntelCoreUltra3 => Some(CpuVendor::Intel),
            Platform::Laptop13Amd7080
            | Platform::Laptop13AmdAi300
            | Platform::Laptop16Amd7080
            | Platform::Laptop16AmdAi300
            | Platform::DesktopAmdAiMax300
            | Platform::DesktopAmdAiMax400 => Some(CpuVendor::Amd),
            Platform::GenericFramework(..) => None,
            Platform::UnknownSystem => None,
        }
    }
    pub fn which_family(self) -> Option<PlatformFamily> {
        match self {
            Platform::Laptop12IntelGen13 | Platform::Laptop12IntelCore3 => {
                Some(PlatformFamily::Framework12)
            }
            Platform::Laptop13IntelGen11
            | Platform::Laptop13IntelGen12
            | Platform::Laptop13IntelGen13
            | Platform::Laptop13IntelCoreUltra1
            | Platform::Laptop13IntelCoreUltra3
            | Platform::Laptop13Amd7080
            | Platform::Laptop13AmdAi300 => Some(PlatformFamily::Framework13),
            Platform::Laptop16Amd7080 => Some(PlatformFamily::Framework16),
            Platform::Laptop16AmdAi300 => Some(PlatformFamily::Framework16),
            Platform::DesktopAmdAiMax300 | Platform::DesktopAmdAiMax400 => {
                Some(PlatformFamily::FrameworkDesktop)
            }
            Platform::GenericFramework(..) => None,
            Platform::UnknownSystem => None,
        }
    }
}

#[derive(Debug)]
pub struct Config {
    // TODO: Actually set and read this
    pub _verbose: bool,
    pub platform: Platform,
}

impl Config {
    pub fn set(platform: Platform) {
        #[cfg(not(feature = "uefi"))]
        let mut config = CONFIG.lock().unwrap();
        #[cfg(feature = "uefi")]
        let mut config = CONFIG.lock();

        if (*config).is_none() {
            *config = Some(Config {
                _verbose: false,
                platform,
            });
        }
    }
    pub fn is_set() -> bool {
        #[cfg(not(feature = "uefi"))]
        let config = CONFIG.lock().unwrap();
        #[cfg(feature = "uefi")]
        let config = CONFIG.lock();

        (*config).is_some()
    }

    pub fn get() -> MutexGuard<'static, Option<Self>> {
        trace!("Config::get() entry");
        let unset = {
            #[cfg(not(feature = "uefi"))]
            let config = CONFIG.lock().unwrap();
            #[cfg(feature = "uefi")]
            let config = CONFIG.lock();
            (*config).is_none()
        };
        let new_config = if unset {
            // get_platform will call Config::get() recursively,
            // can't hold the lock when calling it
            smbios::get_platform().map(|platform| Config {
                _verbose: false,
                platform,
            })
        } else {
            None
        };

        #[cfg(not(feature = "uefi"))]
        let mut config = CONFIG.lock().unwrap();
        #[cfg(feature = "uefi")]
        let mut config = CONFIG.lock();

        if new_config.is_some() {
            trace!("Config::get() initializing");
            *config = new_config;
        }

        // TODO: See if we can map the Option::unwrap before returning
        assert!((*config).is_some());
        config
    }
}

lazy_static! {
    static ref CONFIG: Arc<Mutex<Option<Config>>> = Arc::new(Mutex::new(None));
}

/// Convert any type to a u8 slice (Like a C byte buffer)
pub unsafe fn any_as_u8_slice<T: Sized>(p: &T) -> &[u8] {
    let len = ::core::mem::size_of::<T>();
    ::core::slice::from_raw_parts((p as *const T) as *const u8, len)
}

/// Convert any type to a mut u8 slice (Like a C byte buffer)
#[cfg(feature = "rusb")]
pub unsafe fn any_as_mut_u8_slice<T: Sized>(p: &mut T) -> &mut [u8] {
    let len = ::core::mem::size_of::<T>();
    ::core::slice::from_raw_parts_mut((p as *mut T) as *mut u8, len)
}

/// Convert an array/slice of any type to a u8 slice (Like a C byte buffer)
pub unsafe fn any_vec_as_u8_slice<T: Sized>(p: &[T]) -> &[u8] {
    let len = ::core::mem::size_of_val(p);
    ::core::slice::from_raw_parts(p.as_ptr() as *const u8, len)
}

/// Print a byte buffer as a series of hex bytes
pub fn print_buffer(buffer: &[u8]) {
    for byte in buffer {
        print!("{:02x}", byte);
    }
    println!();
}

fn print_chunk(buffer: &[u8], newline: bool) {
    for (i, byte) in buffer.iter().enumerate() {
        if i % 2 == 0 {
            print!(" ")
        }
        print!("{:02x}", byte);
    }
    if newline {
        println!();
    }
}

// Example:
// Input: [0x00; 0x16]
// Output: ................
// Input: [a000 0036 626e 0300 c511 8035 0000 0000]
// Output: ...6bn.....5....
fn print_ascii_buffer(buffer: &[u8], newline: bool) {
    for byte in buffer {
        // If printable, print, else display a dot
        if *byte >= 32 && *byte <= 127 {
            print!("{}", *byte as char);
        } else {
            print!(".")
        }
    }
    if newline {
        println!();
    }
}

/// Print a big byte buffer
///
/// Because it's long it'll be printed in several lines, each 16 bytes
///
/// Example
///
/// print_multiline_buffer(&[0xa0, 0x00, 0x00, 0x36, 0x62, 0x6e, 0x03, 0x00, 0xc5, 0x11, 0x80, 0x35, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], 0x2000)
/// Output:
/// 00002000: a000 0036 626e 0300 c511 8035 0000 0000  ...6bn.....5....
/// 00002010: 0000 0000 0000 0000 0000 0000 0000 00    ................
pub fn print_multiline_buffer(buffer: &[u8], offset: usize) {
    let chunk_size = 16;
    for (i, chunk) in buffer.chunks(chunk_size).enumerate() {
        print!("{:08x}:", offset + i * chunk_size);
        print_chunk(chunk, false);

        // Make sure ASCII section aligns, even if less than 16 byte chunks
        if chunk.len() < 16 {
            let byte_padding = 16 - chunk.len();
            let space_padding = byte_padding / 2;
            let padding = byte_padding * 2 + space_padding;
            print!("{}", " ".repeat(padding));
        }
        print!("  ");

        print_ascii_buffer(chunk, true);
    }
}

/// Find a sequence of bytes in a long slice of bytes
pub fn find_sequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub fn format_duration(duration: &Duration) -> String {
    let hours = duration.as_secs() / 3600;
    let minutes = (duration.as_secs() % 3600) / 60;
    let seconds = duration.as_secs() % 60;
    format!("{:02}h {:02}m {:02}s", hours, minutes, seconds)
}

const PROGRESS_BAR_WIDTH: usize = 40;

/// Render a progress bar line like `Writing [=========>          ]  45%`
pub fn format_progress(label: &str, done: usize, total: usize) -> String {
    let done = core::cmp::min(done, total);
    let filled = (done * PROGRESS_BAR_WIDTH)
        .checked_div(total)
        .unwrap_or(PROGRESS_BAR_WIDTH);
    let pct = (done * 100).checked_div(total).unwrap_or(100);
    let mut bar = String::with_capacity(PROGRESS_BAR_WIDTH);
    for i in 0..PROGRESS_BAR_WIDTH {
        bar.push(if i < filled {
            '='
        } else if i == filled {
            '>'
        } else {
            ' '
        });
    }
    format!("{} [{}] {:>3}%", label, bar, pct)
}

/// Draw a progress bar in place on the current line.
/// Ends the line once `done` reaches `total`.
pub fn print_progress(label: &str, done: usize, total: usize) {
    print!("\r{}", format_progress(label, done, total));
    if done >= total {
        println!();
    }
    #[cfg(not(feature = "uefi"))]
    {
        use std::io::Write;
        let _ = std::io::stdout().flush();
    }
}
