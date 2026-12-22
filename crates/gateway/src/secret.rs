//! Random secrets, and what is kept of them: a secret is told once and only its hash stays.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// `N` random bytes from the system, as text for a URL, a cookie or a header.
pub fn random<const N: usize>() -> std::io::Result<String> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|e| std::io::Error::other(format!("no random numbers from the system: {e}")))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

pub fn hash(secret: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(secret.as_bytes()))
}

/// Whether `secret` is the one `hashed` was made of, in a time that does not tell how near it is.
pub fn is(secret: &str, hashed: &str) -> bool {
    hash(secret).as_bytes().ct_eq(hashed.as_bytes()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_known_by_its_hash_alone() {
        let (a, b) = (random::<32>().unwrap(), random::<32>().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert!(!hash(&a).contains(&a));
        assert!(is(&a, &hash(&a)) && !is(&b, &hash(&a)) && !is("", &hash(&a)) && !is(&a, ""));
    }
}
