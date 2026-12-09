//! What a client and a daemon of different versions say to each other.
//!
//! A client that finds a daemon of another version or build asks it to hot restart into the
//! client's own ([`crate::client::connect_or_start`]). Until it has, the two share only the
//! messages it takes to say hello both ways, to ask for the hot restart, and to refuse it.
//! Those are the first variants of their enums, and in every version from [`BASELINE`] on each
//! keeps its index (postcard writes a variant as its index) and its fields:
//!
//! | message | index | fields |
//! | --- | --- | --- |
//! | [`Request::Hello`] | 0 | `version: u32` |
//! | [`Request::HotRestart`] | 1 | `program: PathBuf` |
//! | [`Notice::Hello`] | 0 | `version: u32`, `build: String` |
//! | [`Notice::Error`] | 1 | `String` |
//!
//! The rules for changing the protocol follow from that:
//!
//! - These four never move, and their fields never change.
//! - Every other message may change, and whatever changes one bumps [`VERSION`]: two builds
//!   whose messages differ never talk under the same number.
//! - A new variant goes at its enum's end, so that the variants before it keep their indices.
//!
//! A daemon from before [`BASELINE`] has other messages at these indices: it cannot be asked
//! to hot restart, and a client says so rather than ask ([`crate::client::Mismatch`]).
//!
//! [`Request::Hello`]: crate::Request::Hello
//! [`Request::HotRestart`]: crate::Request::HotRestart
//! [`Notice::Hello`]: crate::Notice::Hello
//! [`Notice::Error`]: crate::Notice::Error
//! [`VERSION`]: crate::VERSION

/// The first protocol whose first variants are the four above: the first published one.
pub const BASELINE: u32 = 34;

const _: () = assert!(BASELINE <= crate::VERSION);

#[cfg(test)]
mod tests {
    use serde::{Serialize, de::DeserializeOwned};

    use crate::{Notice, Request};

    /// `message` is written as `bytes`, and `bytes` read as `message`.
    fn frozen<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(message: T, bytes: &[u8]) {
        assert_eq!(postcard::to_stdvec(&message).unwrap(), bytes, "{message:?}");
        assert_eq!(postcard::from_bytes::<T>(bytes).unwrap(), message);
    }

    #[test]
    fn what_a_client_asks_a_daemon_of_any_version_stays_as_it_is() {
        frozen(Request::Hello { version: 5 }, &[0, 5]);
        frozen(Request::HotRestart { program: "/d".into() }, &[1, 2, b'/', b'd']);
    }

    #[test]
    fn what_a_daemon_of_any_version_answers_stays_as_it_is() {
        frozen(Notice::Hello { version: 5, build: "b".into() }, &[0, 5, 1, b'b']);
        frozen(Notice::Error("no".into()), &[1, 2, b'n', b'o']);
    }
}
