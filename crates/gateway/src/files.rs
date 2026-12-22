//! A picture or a file from a device: kept as one a window sends to another machine is, with the
//! same limit and the same care for its name, and without the place a picture was taken. Its
//! path goes into a session as text the page types.

use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};

use http_body_util::BodyExt;
use hyper::{HeaderMap, Request, Response, StatusCode, body::Incoming, header};
use serde_json::json;
use subline_terminal_proto::{
    photo::{Cleaned, without_place},
    remote::upload,
};
use tokio::time::timeout;

use crate::{
    server::{Body, Server, failed, json_of, refused},
    store::Device,
};

/// The header with the file's name, its bytes beside letters and digits as `%XX`.
const NAME: &str = "x-subline-name";
/// The most taken of one file whatever the settings let a window send: it is held in memory while
/// the place is removed.
const MOST: u64 = 100 << 20;
/// How long a device may send nothing, and how long one file may take in all.
const QUIET: Duration = Duration::from_secs(20);
const WITHIN: Duration = Duration::from_secs(15 * 60);

/// The most bytes of a file by the setting `remote.upload_limit`, as the command printed it.
pub fn limit(setting: &str) -> u64 {
    setting.trim().parse::<f64>().map_or(MOST, |mb| ((mb.max(0.0) * f64::from(1 << 20)) as u64).min(MOST))
}

/// What `%XX` in `text` stands for; none when it is not written so.
fn decoded(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(b) = bytes.next() {
        let mut digit = || (bytes.next()? as char).to_digit(16);
        out.push(if b == b'%' { (digit()? * 16 + digit()?) as u8 } else { b });
    }
    String::from_utf8(out).ok()
}

fn name(headers: &HeaderMap) -> Option<String> {
    decoded(headers.get(NAME)?.to_str().ok()?)
}

impl Server {
    /// Takes a file, and answers with its path as a word to be typed.
    pub async fn file(self: Arc<Self>, request: Request<Incoming>, device: &Device) -> Response<Body> {
        if !self.may.and(device.may).input {
            return refused(StatusCode::FORBIDDEN, "input");
        }
        if request.headers().get(header::CONTENT_TYPE).is_none_or(|kind| kind != "application/octet-stream") {
            return refused(StatusCode::UNSUPPORTED_MEDIA_TYPE, "type");
        }
        let Some(name) = name(request.headers()) else { return refused(StatusCode::BAD_REQUEST, "name") };
        let limit = self.terminal.file_limit().await;
        let announced = request.headers().get(header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
        if announced.is_some_and(|len| len > limit) {
            return refused(StatusCode::PAYLOAD_TOO_LARGE, "size");
        }
        // One file at a time is in memory, whoever sends it.
        let Ok(_turn) = timeout(QUIET, self.receiving.lock()).await else {
            return refused(StatusCode::SERVICE_UNAVAILABLE, "busy");
        };
        let bytes = match received(request.into_body(), limit).await {
            Ok(bytes) => bytes,
            Err(refusal) => return refusal,
        };
        // It may have been revoked while it sent.
        if !self.store.holds(device.id) {
            return refused(StatusCode::UNAUTHORIZED, "device");
        }
        let kept = tokio::task::spawn_blocking(move || {
            let (bytes, picture) = match without_place(bytes) {
                Ok(Cleaned::Picture(bytes)) => (bytes, true),
                Ok(Cleaned::Other(bytes)) => (bytes, false),
                Err(_) => return Ok(None),
            };
            upload::keep(&name, &bytes).map(|path| Some((path, picture)))
        });
        match kept.await.unwrap_or_else(|e| Err(io::Error::other(e))) {
            Ok(Some((path, picture))) => match path.to_str() {
                Some(path) => json_of(StatusCode::OK, &json!({ "word": upload::quoted(path), "place_removed": picture })),
                None => failed(&io::Error::other(format!("{}: not a path that can be typed", path.display()))),
            },
            Ok(None) => refused(StatusCode::UNPROCESSABLE_ENTITY, "damaged"),
            Err(e) => failed(&e),
        }
    }
}

/// All of a file, no longer than `limit`.
async fn received(mut from: Incoming, limit: u64) -> Result<Vec<u8>, Response<Body>> {
    let began = Instant::now();
    let mut bytes = Vec::new();
    loop {
        let frame = match timeout(QUIET, from.frame()).await {
            Err(_) => return Err(refused(StatusCode::REQUEST_TIMEOUT, "time")),
            Ok(None) => return Ok(bytes),
            Ok(Some(Err(_))) => return Err(refused(StatusCode::BAD_REQUEST, "body")),
            Ok(Some(Ok(frame))) => frame,
        };
        if began.elapsed() > WITHIN {
            return Err(refused(StatusCode::REQUEST_TIMEOUT, "time"));
        }
        let Ok(data) = frame.into_data() else { continue };
        if bytes.len() as u64 + data.len() as u64 > limit {
            return Err(refused(StatusCode::PAYLOAD_TOO_LARGE, "size"));
        }
        bytes.extend_from_slice(&data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_comes_in_any_language_and_the_limit_has_an_end() {
        assert_eq!(decoded("a%20%ED%95%9C.jpg").as_deref(), Some("a 한.jpg"));
        for wrong in ["%", "%4", "%zz", "%ff"] {
            assert_eq!(decoded(wrong), None, "{wrong}");
        }
        assert_eq!((limit("2.0\n"), limit("4096"), limit("")), (2 << 20, MOST, MOST));
    }
}
