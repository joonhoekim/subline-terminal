//! Pictures of the kitty graphics protocol: the daemon keeps their pixels, and the screen has
//! their cells.

use subline_terminal_proto::{self as proto, Notice, Request};

use super::helpers::*;

/// Session `p` with the picture 5 printed, of [`RED_GREEN`] in 3 columns and 2 rows, and its
/// screen; none where the console between the program and the daemon drops the command, which
/// is said.
fn printed(daemon: &Daemon) -> Option<(Client, proto::Screen)> {
    let mut a = attached(daemon, "p");
    a.send(Request::Input(printf(daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,i=5,c=3,r=2,q=2;{RED_GREEN}\\033\\\\after\\n"))));
    // Without the picture, the text is alone on a row of its own.
    let shown = a.until("the picture's cells and the text after them", |n| match n {
        Notice::Screen(s) if s.text().iter().any(|l| l == "after") && s.images.is_empty() => Some(None),
        Notice::Screen(s) if s.text().iter().any(|l| l.ends_with("after")) && !s.images.is_empty() => Some(Some(s.clone())),
        _ => None,
    });
    let Some(screen) = shown else {
        if !cfg!(windows) {
            panic!("a graphics command the terminal did not take: {:?}", a.screen.as_ref().map(proto::Screen::text));
        }
        // On stderr itself: the test harness keeps what a passing test prints.
        let said = "\na test of pictures SKIPPED: the console does not pass graphics commands on to the terminal \
                    (Windows' own does not). It is reported ok without having run.\n\n";
        let _ = std::io::Write::write_all(&mut std::io::stderr(), said.as_bytes());
        return None;
    };
    Some((a, screen))
}

const RED_GREEN_PIXELS: [u8; 8] = [255, 0, 0, 255, 0, 255, 0, 255];

#[test]
fn a_picture_printed_is_cells_of_the_screen_and_its_pixels_are_fetched() {
    let daemon = start("pictures");
    let Some((mut a, screen)) = printed(&daemon) else { return };
    assert_eq!(screen.images, [proto::ImageRef { id: 5, version: 1, width: 2, height: 1, cols: 3, rows: 2 }]);
    let cells: Vec<&proto::Cell> = screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).collect();
    assert_eq!(cells.len(), 6);
    assert!(cells.iter().all(|c| c.fg == proto::Color::Indexed(5)));
    let marks = |row, col| [row, col].map(|n| proto::image::mark(n).unwrap()).iter().collect::<String>();
    assert_eq!((cells[0].extra.clone(), cells[5].extra.clone()), (Some(marks(0, 0)), Some(marks(1, 2))));
    assert_eq!(picture(&mut a, 5), (1, 2, 1, RED_GREEN_PIXELS.to_vec()));
    assert_eq!(picture(&mut a, 6), (0, 0, 0, Vec::new()), "there is none");
}

#[test]
fn other_pixels_under_the_id_of_a_picture_are_its_next_version_in_the_same_cells() {
    let daemon = start("pictures-version");
    let Some((mut a, _)) = printed(&daemon) else { return };
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\"))));
    pictures(&mut a, "the next version", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 3, rows: 2 }]);
    assert_eq!(picture(&mut a, 5), (2, 2, 1, vec![0, 0, 255, 255, 255, 255, 255, 255]));
}

#[test]
fn a_picture_that_comes_in_pieces_and_without_an_id_is_given_one() {
    let daemon = start("pictures-pieces");
    let Some((mut a, _)) = printed(&daemon) else { return };
    let (first, rest) = RED_GREEN.split_at(4);
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,m=1;{first}\\033\\\\\\033_Gm=0;{rest}\\033\\\\"))));
    let screen = pictures(&mut a, "two pictures", |i| i.len() == 2);
    let given = screen.images.iter().find(|i| i.id != 5).unwrap().id;
    assert_eq!(picture(&mut a, given), (2, 2, 1, RED_GREEN_PIXELS.to_vec()));
}

#[test]
fn a_picture_deleted_leaves_blank_cells_and_the_others_as_they_were() {
    let daemon = start("pictures-deleted");
    let Some((mut a, _)) = printed(&daemon) else { return };
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,i=6,q=2;{BLUE_WHITE}\\033\\\\"))));
    pictures(&mut a, "two pictures", |i| i.len() == 2);
    a.send(Request::Input(printf(&daemon, "\\033_Ga=d,d=I,i=5\\033\\\\")));
    let screen = pictures(&mut a, "one picture", |i| i.len() == 1 && i[0].id == 6);
    assert_eq!(screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).count(), 1);
    assert_eq!(picture(&mut a, 5), (0, 0, 0, Vec::new()));
}

#[test]
fn a_picture_within_a_synchronized_update_is_put_where_the_text_before_it_left_the_cursor() {
    let daemon = start("pictures-sync");
    let Some((mut a, _)) = printed(&daemon) else { return };
    a.send(Request::Input(printf(&daemon, &format!("\\033[?2026h\\033[2J\\033[Hab\\033_Ga=T,f=32,s=2,v=1,i=9,q=2;{RED_GREEN}\\033\\\\cd\\033[?2026l\\n"))));
    let screen = pictures(&mut a, "the picture between the text", |i| i.len() == 1 && i[0].id == 9);
    assert_eq!(screen.cells[..5].iter().map(|c| c.c).collect::<String>(), format!("ab{}cd", proto::IMAGE_CELL));
}

#[cfg(unix)]
#[test]
fn a_program_asking_about_pictures_is_answered() {
    if !has_bash() {
        return;
    }
    let daemon = start("pictures-asked");
    let mut a = attached(&daemon, "q");
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=1,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<_Gi=31;OK^[>");
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=2,v=1;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<_Gi=31;ENODATA:fewer pixels than its size^[>");
    a.send(Request::Input(unanswered("\\033_Ga=q,i=31,f=24,s=2,v=1,q=2;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<>");
}
