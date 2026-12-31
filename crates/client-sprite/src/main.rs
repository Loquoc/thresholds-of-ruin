#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(not(target_os = "android"))]
fn main() -> Result<(), tor_sprite::Error> {
    tor_sprite::desktop()
}
#[cfg(target_os = "android")]
fn main() {}
