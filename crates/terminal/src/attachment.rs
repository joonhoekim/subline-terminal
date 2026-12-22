//! Only a platform clipboard or file drop supplies pictures. Decode locally
//! and keep the original file path, or write a private PNG for clipboard data.
//! In a window on another machine files of any kind are copied there instead.

use image::DynamicImage;
#[cfg(windows)]
use image::ImageDecoder;
use std::{
    fs::File,
    io::{Cursor, Read},
    path::PathBuf,
};
use subline_terminal_core::{MAX_IMAGE_BYTES, decode_image, view::View};
use subline_terminal_proto::remote::upload::{Content, KEPT, clean};

pub const LIMIT: usize = MAX_IMAGE_BYTES as usize;

pub enum Source {
    File(PathBuf),
    Bytes(Vec<u8>),
    #[cfg(windows)]
    Dib(Vec<u8>),
}

/// How the pictures of the clipboard are named in the temporary folder.
const PASTED: &str = "slt-paste-";

/// A picture shown small: width, height, RGBA.
type Preview = (u32, u32, Vec<u8>);
/// How many pictures are read to be shown small, of the files sent to another machine at once.
const PREVIEWS: usize = 4;

/// The files and pictures pasted, or dropped at `at`: false when they are not taken, and what
/// text there is may be pasted.
pub fn paste_all(sources: Vec<Source>, view: &mut View, at: Option<(f64, f64)>) -> bool {
    if !view.on_another_machine() {
        return sources.into_iter().next().is_some_and(|source| source.paste(view, at));
    }
    let (mut files, mut previews) = (Vec::new(), Vec::new());
    for source in sources {
        let shown = previews.len() < PREVIEWS;
        let Some((content, preview)) = source.into_content(shown) else { continue };
        files.push(content);
        previews.extend(preview);
    }
    let any = !files.is_empty();
    view.send_files(files, previews, at);
    any
}

/// The file a `file://` address of this machine names, whatever is in its name.
#[cfg(unix)]
fn url_path(url: &str) -> Option<PathBuf> {
    let raw = url.strip_prefix("file://")?;
    let raw = raw.strip_prefix("localhost/").map_or(raw, |_| &raw[9..]);
    if !raw.starts_with('/') || raw.starts_with("//") {
        return None;
    }
    let mut bytes = raw.bytes();
    let mut path = Vec::new();
    while let Some(b) = bytes.next() {
        path.push(if b == b'%' {
            let hi = (bytes.next()? as char).to_digit(16)?;
            let lo = (bytes.next()? as char).to_digit(16)?;
            (hi * 16 + lo) as u8
        } else {
            b
        });
    }
    if path.contains(&0) {
        return None;
    }
    Some(PathBuf::from(<std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(path)))
}

/// The files a list of addresses names (`text/uri-list`), in its order. One whose path cannot
/// be typed is left out, unless the files are to be copied to another machine.
#[cfg(unix)]
pub fn local_files<'a>(urls: impl IntoIterator<Item = &'a str>, any_name: bool) -> Vec<Source> {
    let typed = |path: &PathBuf| any_name || path.to_str().is_some_and(|p| !p.chars().any(char::is_control));
    urls.into_iter().filter_map(|url| url_path(url.trim_end_matches(['\r', '\n']))).filter(typed).map(Source::File).collect()
}

#[cfg(windows)]
fn decode(decoder: impl ImageDecoder) -> Option<DynamicImage> {
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16 << 20 || decoder.total_bytes() > 128 << 20 {
        return None;
    }
    DynamicImage::from_decoder(decoder).ok()
}

fn read(data: &[u8]) -> Option<DynamicImage> {
    Some(DynamicImage::ImageRgba8(decode_image(data).ok()?.pixels))
}

impl Source {
    fn load(self) -> Option<(DynamicImage, Option<PathBuf>)> {
        match self {
            Self::File(path) => {
                let info = path.metadata().ok()?;
                if !path.is_absolute() || !info.is_file() || info.len() > LIMIT as u64 {
                    return None;
                }
                let mut bytes = Vec::new();
                File::open(&path).ok()?.take(LIMIT as u64 + 1).read_to_end(&mut bytes).ok()?;
                Some((read(&bytes)?, Some(path)))
            }
            Self::Bytes(bytes) => Some((read(&bytes)?, None)),
            #[cfg(windows)]
            Self::Dib(bytes) => Some((decode(image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(bytes)).ok()?)?, None)),
        }
    }

    /// What is copied to another machine, and the picture to show small when it is one and
    /// `shown`; none when it is of the clipboard and no picture.
    fn into_content(self, shown: bool) -> Option<(Content, Option<Preview>)> {
        let small = |image: DynamicImage| {
            let pixels = image.into_rgba8();
            let (w, h) = pixels.dimensions();
            (w, h, pixels.into_raw())
        };
        if let Self::File(path) = &self {
            let picture = path.extension().and_then(image::ImageFormat::from_extension).is_some();
            let content = Content::File(path.clone());
            let preview = if shown && picture { self.load().map(|(image, _)| small(image)) } else { None };
            return Some((content, preview));
        }
        let (image, _) = self.load()?;
        let mut png = Cursor::new(Vec::new());
        image.write_to(&mut png, image::ImageFormat::Png).ok()?;
        Some((Content::Bytes("pasted.png".into(), png.into_inner()), shown.then(|| small(image))))
    }

    fn paste(self, view: &mut View, at: Option<(f64, f64)>) -> bool {
        let Some((image, file)) = self.load() else {
            return false;
        };
        let mut temporary = None;
        let path = match file {
            Some(path) => path,
            None => {
                clean(&std::env::temp_dir(), PASTED, KEPT);
                let Ok(mut png) = tempfile::Builder::new().prefix(PASTED).suffix(".png").tempfile() else { return false };
                if image.write_to(&mut png, image::ImageFormat::Png).is_err() {
                    return false;
                }
                let path = png.path().to_owned();
                temporary = Some(png);
                path
            }
        };
        let Some(path) = path.to_str() else { return false };
        let pixels = image.into_rgba8();
        if !view.paste_picture(path, pixels.dimensions(), pixels.into_raw(), at) {
            return false;
        }
        if let Some(temp) = temporary {
            let _ = temp.keep();
        }
        true
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn a_clipboard_png_keeps_its_dimensions_and_alpha() {
        let original = DynamicImage::new_rgba8(3, 2);
        let mut bytes = Cursor::new(Vec::new());
        original.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        let (decoded, file) = Source::Bytes(bytes.into_inner()).load().unwrap();
        assert!(file.is_none());
        assert_eq!(decoded, original);
    }
    #[test]
    fn only_local_image_file_urls_can_be_dropped() {
        let files = |urls: &[&str], any_name| -> Vec<PathBuf> {
            local_files(urls.iter().copied(), any_name).into_iter().map(|s| if let Source::File(path) = s { path } else { panic!() }).collect()
        };
        let taken = ["file://localhost/tmp/a%20b.png\r", "# a comment", "file:///tmp/c"];
        assert_eq!(files(&taken, false), [PathBuf::from("/tmp/a b.png"), "/tmp/c".into()], "in their order");
        assert!(files(&["https://a/b.png", "file://server/tmp/a.png", "file:///tmp/a%00b"], true).is_empty());
        let odd = ["file:///tmp/a%0Ab", "file:///tmp/%ff"];
        assert!(files(&odd, false).is_empty(), "no path to type");
        assert_eq!(files(&odd, true).len(), 2, "but a file to copy");
        assert!(Source::Bytes(b"not an image".to_vec()).load().is_none());
        assert!(Source::Bytes(b"not an image".to_vec()).into_content(true).is_none());
    }
    #[test]
    fn a_clipboard_picture_is_sent_to_another_machine_as_a_png() {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(3, 2).write_to(&mut bytes, image::ImageFormat::Bmp).unwrap();
        let (content, preview) = Source::Bytes(bytes.into_inner()).into_content(true).unwrap();
        let Content::Bytes(name, png) = content else { panic!() };
        assert!(name.ends_with(".png") && png.starts_with(b"\x89PNG"));
        assert_eq!(preview.map(|(w, h, _)| (w, h)), Some((3, 2)));
    }
}
