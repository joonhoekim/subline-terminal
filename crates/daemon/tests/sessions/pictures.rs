//! Pictures of the kitty graphics protocol: the daemon keeps their pixels, and the screen has
//! their cells.

use subline_terminal_proto::{self as proto, Request};

use super::helpers::*;

#[test]
fn a_picture_printed_is_cells_of_the_screen_and_its_pixels_are_fetched() {
    let daemon = start("pictures");
    let mut a = attached(&daemon, "p");
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,i=5,c=3,r=2,q=2;{RED_GREEN}\\033\\\\after\\n"))));
    let screen = pictures(&mut a, "the picture's cells", |i| i == [proto::ImageRef { id: 5, version: 1, width: 2, height: 1, cols: 3, rows: 2 }]);
    let cells: Vec<&proto::Cell> = screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).collect();
    assert_eq!(cells.len(), 6);
    assert!(cells.iter().all(|c| c.fg == proto::Color::Indexed(5)));
    let marks = |row, col| [row, col].map(|n| proto::image::mark(n).unwrap()).iter().collect::<String>();
    assert_eq!((cells[0].extra.clone(), cells[5].extra.clone()), (Some(marks(0, 0)), Some(marks(1, 2))));
    assert!(screen.text().iter().any(|l| l.ends_with("after")), "text goes on after it: {:?}", screen.text());
    assert_eq!(picture(&mut a, 5), (1, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));
    assert_eq!(picture(&mut a, 6), (0, 0, 0, Vec::new()));

    // Other pixels under the same id: another version, the cells as they were.
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=t,f=32,s=2,v=1,i=5,q=2;{BLUE_WHITE}\\033\\\\"))));
    pictures(&mut a, "the next version", |i| i == [proto::ImageRef { id: 5, version: 2, width: 2, height: 1, cols: 3, rows: 2 }]);
    assert_eq!(picture(&mut a, 5), (2, 2, 1, vec![0, 0, 255, 255, 255, 255, 255, 255]));

    // In pieces and without an id: the daemon gives it one.
    let (first, rest) = RED_GREEN.split_at(4);
    a.send(Request::Input(printf(&daemon, &format!("\\033_Ga=T,f=32,s=2,v=1,m=1;{first}\\033\\\\\\033_Gm=0;{rest}\\033\\\\"))));
    let screen = pictures(&mut a, "two pictures", |i| i.len() == 2);
    let given = screen.images.iter().find(|i| i.id != 5).unwrap().id;
    assert_eq!(picture(&mut a, given), (3, 2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]));

    // Deleted, its cells are blank and it is in no screen.
    a.send(Request::Input(printf(&daemon, "\\033_Ga=d,d=I,i=5\\033\\\\")));
    let screen = pictures(&mut a, "one picture", |i| i.len() == 1 && i[0].id == given);
    assert_eq!(screen.cells.iter().filter(|c| c.c == proto::IMAGE_CELL).count(), 1);
    assert_eq!(picture(&mut a, 5), (0, 0, 0, Vec::new()));

    // Within a synchronized update too it is put where the text before it left the cursor.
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
    a.send(Request::Input(answer("\\033_Ga=q,i=31,f=24,s=2,v=1,q=2;AAAA\\033\\\\\\\\", "\\\\\\\\")));
    a.until_text("<>");
}
