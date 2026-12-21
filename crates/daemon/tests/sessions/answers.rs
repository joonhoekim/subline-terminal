//! What a program asks of the terminal, answered by the daemon. On Windows the console answers
//! the questions itself: these run on Unix alone.

use subline_terminal_proto::{self as proto, Request, Size};

use super::helpers::*;

#[test]
fn programs_asking_for_the_windows_colours_get_them() {
    if !has_bash() {
        return;
    }
    let daemon = start("colours");
    let mut a = attached(&daemon, "c");
    let mut colors = proto::Colors { background: [0x10, 0x20, 0x30], ..proto::Colors::default() };
    colors.named[1] = [0xff, 0, 0];
    a.send(Request::Colors(colors));
    a.send(Request::Input(answer("\\033]11;?\\007", "\\a")));
    a.until_text("<]11;rgb:1010/2020/3030>");
    a.send(Request::Input(answer("\\033]4;1;?\\007", "\\a")));
    a.until_text("<]4;1;rgb:ffff/0000/0000>");
    // A colour the program set itself is the one it hears back.
    a.send(Request::Input(b"printf '\\033]4;1;rgb:00/ff/00\\007'\n".to_vec()));
    a.send(Request::Input(answer("\\033]4;1;?\\007", "\\a")));
    a.until_text("<]4;1;rgb:0000/ffff/0000>");
}

#[test]
fn the_cursor_and_the_terminal_answer_when_asked() {
    if !has_bash() {
        return;
    }
    let daemon = start("answers");
    let mut a = attached(&daemon, "q");
    // Put there first: where a shell's echo leaves the cursor differs (dash, or bash as macOS's sh).
    a.send(Request::Input(answer("\\033[2;5H\\033[6n", "R")));
    a.until_text("<[2;5>");
    a.send(Request::Input(answer("\\033[c", "c")));
    a.until_text("<[?6;4>");
    a.send(Request::Input(answer("\\033[>1u\\033[?u", "u")));
    a.until_text("<[?1>");
}

#[test]
fn what_the_parser_does_not_know_is_answered_too() {
    if !has_bash() {
        return;
    }
    let daemon = start("asks");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(answer("\\033[?996n", "n")));
    a.until_text("<[?997;1>");
    a.send(Request::Input(answer("\\033[>q", "\\\\\\\\")));
    a.until_text(&format!("<P>|subline-terminal {}^[>", env!("CARGO_PKG_VERSION")));
    a.send(Request::Input(answer("\\033]7501;?\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<]7501;?^[>");
    a.send(Request::Input(answer("\\033[16t", "t")));
    a.until_text(&format!("<[6;{};{}>", SIZE.cell_height, SIZE.cell_width));
    a.send(Request::Input(answer("\\033[4 q\\033P\\$q q\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<P1$r4 q^[>");
    a.send(Request::Input(answer("\\033P+q524742\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<P1+r524742^[>");
}

#[test]
fn a_program_that_asked_hears_the_scheme_and_the_size_change() {
    if !has_bash() {
        return;
    }
    let daemon = start("told");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(listen("\\033[?2031h", "n")));
    a.until_text("ready");
    let light = proto::Colors { background: [0xfa, 0xfa, 0xfa], ..proto::Colors::default() };
    a.send(Request::Colors(light));
    a.until_text("<[?997;2>");
    a.send(Request::Input(named("now", "\\033[?996n", "n")));
    a.until_text("now<[?997;2>");
    // The mode the parser does not know is reported as it is, on or off.
    a.send(Request::Input(answer("\\033[?2031\\$p", "y")));
    a.until_text("<[?2031;1$>");
    a.send(Request::Input(answer("\\033[?2048\\$p", "y")));
    a.until_text("<[?2048;2$>");
    // The size at once when asked for, then whenever it changes.
    a.send(Request::Input(answer("\\033[?2048h", "t")));
    a.until_text(&format!("<[48;{};{};{};{}>", SIZE.rows, SIZE.cols, SIZE.rows * SIZE.cell_height, SIZE.cols * SIZE.cell_width));
    a.send(Request::Input(listen("", "t")));
    a.until_text("ready");
    a.send(Request::Resize(Size { cols: 60, ..SIZE }));
    a.until_text(&format!("<[48;{};60;{};{}>", SIZE.rows, SIZE.rows * SIZE.cell_height, 60 * SIZE.cell_width));
    // A reset takes the modes away.
    a.send(Request::Input(b"printf '\\033[!p'\n".to_vec()));
    a.send(Request::Input(answer("\\033[?2031\\$p", "y")));
    a.until_text("<[?2031;2$>");
}
