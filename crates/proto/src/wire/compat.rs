//! What a client and a daemon of different versions say to each other.
//!
//! A client that finds a daemon of another version or build asks it to become the client's own
//! (see [`crate::client::connect_or_start`]). Until it has, the two share only these four messages, so
//! each keeps its place in its enum (postcard writes a variant as its index) and its fields in
//! every version, as they have been since protocol 3, the first whose daemon upgrades:
//!
//! | message | index | fields |
//! | --- | --- | --- |
//! | [`Request::Hello`] | 0 | `version: u32` |
//! | [`Request::Upgrade`] | 11 | `program: PathBuf` |
//! | [`Notice::Hello`] | 0 | `version: u32`, `build: String` |
//! | [`Notice::Error`] | 7 | `String` |
//!
//! Every other variant may change with [`crate::VERSION`]; a new one goes at its enum's end.
//!
//! [`Request::Hello`]: crate::Request::Hello
//! [`Request::Upgrade`]: crate::Request::Upgrade
//! [`Notice::Hello`]: crate::Notice::Hello
//! [`Notice::Error`]: crate::Notice::Error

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
        frozen(Request::Upgrade { program: "/d".into() }, &[11, 2, b'/', b'd']);
    }

    #[test]
    fn what_a_daemon_of_any_version_answers_stays_as_it_is() {
        frozen(Notice::Hello { version: 5, build: "b".into() }, &[0, 5, 1, b'b']);
        frozen(Notice::Error("no".into()), &[7, 2, b'n', b'o']);
    }
}
