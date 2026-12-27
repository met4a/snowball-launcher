#[cfg(all(unix, not(target_os = "macos")))]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod registry;
#[cfg(windows)]
mod windows;

#[cfg(all(unix, not(target_os = "macos")))]
use linux as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(windows)]
use windows as imp;

use std::path::Path;

pub fn register(exe: &Path) -> anyhow::Result<()> {
    imp::register(exe)
}

/// Opens `.sc` and `.mrpack` files with this launcher. An app someone picked in Windows itself stays, since
/// Windows puts that choice first
#[cfg(windows)]
pub fn register_packs(exe: &Path) -> anyhow::Result<()> {
    imp::register_packs(r"Software\Classes", exe)
}

#[must_use]
pub fn is_registered() -> bool {
    imp::is_registered()
}
