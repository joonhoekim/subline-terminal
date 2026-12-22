//! The page's files, in the program.

pub fn file(path: &str) -> Option<(&'static str, &'static [u8])> {
    Some(match path {
        "/" => ("text/html; charset=utf-8", include_bytes!("page/index.html")),
        "/app.js" => ("text/javascript; charset=utf-8", include_bytes!("page/app.js")),
        "/card.js" => ("text/javascript; charset=utf-8", include_bytes!("page/card.js")),
        "/files.js" => ("text/javascript; charset=utf-8", include_bytes!("page/files.js")),
        "/work.js" => ("text/javascript; charset=utf-8", include_bytes!("page/work.js")),
        "/visible.js" => ("text/javascript; charset=utf-8", include_bytes!("page/visible.js")),
        "/screen.js" => ("text/javascript; charset=utf-8", include_bytes!("page/screen.js")),
        "/words.js" => ("text/javascript; charset=utf-8", include_bytes!("page/words.js")),
        "/style.css" => ("text/css; charset=utf-8", include_bytes!("page/style.css")),
        "/icon.svg" => ("image/svg+xml", include_bytes!("page/icon.svg")),
        _ => return None,
    })
}
