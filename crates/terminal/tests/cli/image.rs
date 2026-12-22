//! A captured tool result must never contain Kitty graphics. A session's PTY must.

use super::helpers::*;
#[cfg(unix)]
use subline_terminal_proto::{Notice, Request};

#[test]
fn captured_output_contains_no_graphics() {
    let err = said(terminal().env_remove("SUBLINE_TERMINAL_ID").args(["image", "unused.png"])).unwrap_err();
    assert!(err.contains("needs terminal output"), "{err}");
    let err = said(terminal().env("SUBLINE_TERMINAL_ID", "1").env("SUBLINE_TERMINAL_REMOTE", "example").args(["image", "unused.png"])).unwrap_err();
    assert!(err.contains("needs terminal output"), "{err}");
}

#[cfg(unix)]
#[test]
fn stdin_and_a_file_draw_in_the_pty_without_covering_later_text() {
    let daemon = start("image");
    let file = std::fs::File::create(daemon.dir.join("one.png")).unwrap();
    let mut encoder = png::Encoder::new(file, 128, 32);
    encoder.set_compression(png::Compression::NoCompression);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[128; 128 * 32]).unwrap();
    writer.finish().unwrap();
    image::RgbImage::new(128, 32).save(daemon.dir.join("photo.jpg")).unwrap();
    daemon.bash_session("art", Some(&daemon.dir));
    let mut window = window_on(&daemon, "art");
    let bin = env!("CARGO_BIN_EXE_subline-terminal").replace('\'', "'\\''");
    window.send(Request::Input(format!("'{bin}' image one.png && '{bin}' image - <photo.jpg && printf 'all%s\\n' good\r").into_bytes()));
    window.until("both pictures followed by text", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l == "allgood") => {
            assert_eq!(s.images.len(), 2);
            assert!(s.images.iter().all(|image| (image.width, image.height) == (128, 32)));
            Some(())
        }
        _ => None,
    });
}
