//! What is drawn: at the display's pixels, the glyphs the window draws itself, and the
//! settings of line height, padding and opacity.

use super::helpers::*;
use super::rig::{self, Rig, Win};

#[test]
fn a_fractional_scale_draws_at_the_displays_pixels() {
    let Some(mut rig) = Rig::start_with("frac", (1800, 1200), 1.5) else { return };
    let win = rig.open(&["new", "frac"]);
    let s = win.until("the prompt at 1.5", |s| s["scale"] == 1.5 && Win::at_prompt(s));
    let (w, h) = (f(&s["size"][0]), f(&s["size"][1]));
    assert_eq!((f(&s["buffer"][0]), f(&s["buffer"][1])), ((w * 1.5).round(), (h * 1.5).round()));
    assert_eq!(f(&s["cell"][1]), (14.0f64 * 1.5 * 1.3).round() / 1.5, "cells of the font at its pixels");
    rig.type_text("echo sharp\n");
    win.until("typing", |s| Win::has_line(s, "sharp"));
    rig.shot("fractional");
}

#[test]
fn box_drawing_and_powerline_are_drawn() {
    let Some((rig, win)) = shell("boxes") else { return };
    std::fs::write(
        rig.dir.join("home/boxes.txt"),
        "┌──┬──┐ ╔══╦══╗ ┏━━┳━━┓ ╭──╮ ▁▂▃▄▅▆▇█ ░▒▓\n│ab│cd│ ║ab║cd║ ┃ab┃cd┃ │  │ ▖▗▘▙▚▛▜▝▞▟\n├──┼──┤ ╠══╬══╣ ┣━━╋━━┫ ╰──╯ ┄┅┆┇ ╱╲╳\n└──┴──┘ ╚══╩══╝ ┗━━┻━━┛  \u{e0b0}\u{e0b1}\u{e0b2}\u{e0b3}\u{e0b4}\u{e0b6} \u{e0b8}\u{e0ba}\u{e0bc}\u{e0be}\n",
    )
    .unwrap();
    rig.type_text("cat ~/boxes.txt\n");
    win.until("the boxes", |s| Win::lines(s).iter().any(|l| l.starts_with("└──┴──┘")) && Win::at_prompt(s));
    let shot = rig.dir.join("boxes.png");
    rig.settle();
    rig.screenshot(&shot);
    assert!(colours(&shot) > 2);
    rig.shot("boxes");
}

/// The colour of a pixel of a screenshot.
fn pixel(path: &std::path::Path, (x, y): (u32, u32)) -> [u8; 3] {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let i = (y * info.width + x) as usize * px;
    [buf[i], buf[i + 1], buf[i + 2]]
}

#[test]
fn line_height_and_padding_are_the_settings() {
    let Some(mut rig) = Rig::start("looks") else { return };
    rig.configure("line_height = 2.0\n[window]\ntopbar = false\npadding = 20\n");
    let win = rig.open(&["new", "looks"]);
    let s = win.until("the prompt", Win::at_prompt);
    assert_eq!((f(&s["cell"][1]), f(&s["origin"][0]), f(&s["origin"][1])), (28.0, 20.0, 20.0));
}

#[test]
fn the_background_is_seen_through_as_the_opacity_set() {
    let Some((rig, win)) = shell("opacity") else { return };
    let at = rig.dir.join("opaque.png");
    rig.settle();
    rig.screenshot(&at);
    let (x, y) = (600, 500);
    assert_eq!(pixel(&at, (x, y)), [0x1e, 0x1e, 0x2e], "the background as it is");
    rig.configure("[window]\ntopbar = false\nopacity = 0.5\n");
    rig::wait("a frame with the new opacity", || {
        rig.screenshot(&at);
        (pixel(&at, (x, y)) != [0x1e, 0x1e, 0x2e]).then_some(())
    });
    assert_eq!(win.state().unwrap()["background"], "1e1e2e", "the colour itself as it was");
}
