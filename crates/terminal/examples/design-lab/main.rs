//! Design Lab's off-screen window. `tools/design-lab.py` gives each variant its own settings.

#[cfg(target_os = "macos")]
mod content;
#[cfg(target_os = "macos")]
mod lab;
#[cfg(target_os = "macos")]
#[path = "../../src/platform/macos/render.rs"]
pub mod render;

#[cfg(target_os = "macos")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    objc2::rc::autoreleasepool(|_| lab::run())
}

#[cfg(not(target_os = "macos"))]
fn main() -> Result<(), &'static str> {
    Err("Design Lab needs macOS and Metal")
}
