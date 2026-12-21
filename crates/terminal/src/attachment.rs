//! Only a platform clipboard or file drop supplies pictures. Decode locally
//! and keep the original file path, or write a private PNG for clipboard data.

use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::PathBuf,
};
use subline_terminal_core::view::View;

pub const LIMIT: usize = 32 << 20;

pub enum Source {
    File(PathBuf),
    Bytes(Vec<u8>),
    #[cfg(windows)]
    Dib(Vec<u8>),
}

#[cfg(unix)]
pub fn local_url(url: &str) -> Option<Source> {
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
    let path = String::from_utf8(path).ok()?;
    if path.chars().any(char::is_control) {
        return None;
    }
    Some(Source::File(path.into()))
}

fn decode(decoder: impl ImageDecoder) -> Option<DynamicImage> {
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16 << 20 || decoder.total_bytes() > 128 << 20 {
        return None;
    }
    DynamicImage::from_decoder(decoder).ok()
}

fn read(data: Vec<u8>) -> Option<DynamicImage> {
    if data.len() > LIMIT {
        return None;
    }
    let mut reader = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_alloc = Some(128 << 20);
    reader.limits(limits);
    decode(reader.into_decoder().ok()?)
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
                Some((read(bytes)?, Some(path)))
            }
            Self::Bytes(bytes) => Some((read(bytes)?, None)),
            #[cfg(windows)]
            Self::Dib(bytes) => Some((decode(image::codecs::bmp::BmpDecoder::new_without_file_header(Cursor::new(bytes)).ok()?)?, None)),
        }
    }

    pub fn paste(self, view: &mut View, at: Option<(f64, f64)>) -> bool {
        let Some((image, file)) = self.load() else {
            return false;
        };
        let preview = if image.width().max(image.height()) > 1024 { image.thumbnail(1024, 1024).into_rgba8() } else { image.to_rgba8() };
        let size = preview.dimensions();
        let mut temporary = None;
        let path = match file {
            Some(path) => path,
            None => {
                let Ok(mut png) = tempfile::Builder::new().prefix("slt-paste-").suffix(".png").tempfile() else { return false };
                if image.write_to(&mut png, image::ImageFormat::Png).is_err() {
                    return false;
                }
                let path = png.path().to_owned();
                temporary = Some(png);
                path
            }
        };
        let Some(path) = path.to_str() else { return false };
        if !view.paste_picture(path, size, preview.into_raw(), at) {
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
        let Some(Source::File(path)) = local_url("file://localhost/tmp/a%20b.png") else { panic!() };
        assert_eq!(path, PathBuf::from("/tmp/a b.png"));
        for path in ["https://a/b.png", "file://server/tmp/a.png", "file:///tmp/a%0Ab", "file:///tmp/%ff"] {
            assert!(local_url(path).is_none());
        }
        assert!(Source::Bytes(b"not an image".to_vec()).load().is_none());
    }
}
