//! `names`: names that no session has, for sessions whose work gives them none.

use std::hash::{BuildHasher, RandomState};

use super::Result;

/// Names from the history of computing and mathematics.
const NAMES: &[&str] = &[
    "abel",
    "adleman",
    "agnesi",
    "allen",
    "babbage",
    "backus",
    "banach",
    "bartik",
    "bayes",
    "bellman",
    "boole",
    "borg",
    "brooks",
    "cantor",
    "cerf",
    "chomsky",
    "church",
    "clarke",
    "codd",
    "conway",
    "cook",
    "cray",
    "curry",
    "dahl",
    "diffie",
    "dijkstra",
    "easley",
    "eckert",
    "edmonds",
    "emerson",
    "engelbart",
    "erdos",
    "euclid",
    "euler",
    "fermat",
    "floyd",
    "fourier",
    "galois",
    "gauss",
    "germain",
    "godel",
    "granville",
    "hamilton",
    "hilbert",
    "hoare",
    "holberton",
    "hopper",
    "huffman",
    "hypatia",
    "iverson",
    "johnson",
    "kahan",
    "karp",
    "kay",
    "kernighan",
    "kleene",
    "knuth",
    "kolmogorov",
    "lagrange",
    "lamport",
    "laplace",
    "leibniz",
    "liskov",
    "lovelace",
    "markov",
    "mauchly",
    "mccarthy",
    "merkle",
    "milner",
    "minsky",
    "mirzakhani",
    "moore",
    "naur",
    "neumann",
    "newell",
    "noether",
    "nygaard",
    "pascal",
    "peano",
    "perlman",
    "poincare",
    "postel",
    "rabin",
    "ramanujan",
    "riemann",
    "ritchie",
    "rivest",
    "scott",
    "shamir",
    "shannon",
    "shaw",
    "sifakis",
    "sinclair",
    "sutherland",
    "tarjan",
    "tarski",
    "thompson",
    "torvalds",
    "turing",
    "ulam",
    "valiant",
    "vaughan",
    "weyl",
    "wiener",
    "wilkes",
    "wing",
    "wirth",
    "wozniak",
    "yao",
    "zuse",
];

/// Prints `count` names that no session has, one to a line.
pub fn print_names(count: usize) -> Result<()> {
    let sessions = match super::connect_to_running()? {
        Some(mut daemon) => super::sessions(&mut daemon)?,
        None => Vec::new(),
    };
    for name in free(count, |name| sessions.iter().any(|s| s.name == name))? {
        println!("{name}");
    }
    Ok(())
}

/// `count` names that are not `taken`, others each time: programs that ask at one time are
/// unlikely to be given the same.
fn free(count: usize, taken: impl Fn(&str) -> bool) -> Result<Vec<&'static str>> {
    let mut names: Vec<_> = NAMES.iter().copied().filter(|name| !taken(name)).collect();
    if names.len() < count {
        return Err(format!("only {} names are free", names.len()).into());
    }
    let order = RandomState::new();
    names.sort_by_cached_key(|name| order.hash_one(name));
    names.truncate(count);
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_names_are_apart_and_need_no_quotes() {
        let mut seen = HashSet::new();
        for name in NAMES {
            assert!(seen.insert(name), "{name} is there twice");
            assert!(!name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase()), "{name}");
        }
    }

    #[test]
    fn free_names_are_not_taken_and_not_always_the_same() {
        let taken = |name: &str| name != "noether" && name != "turing";
        let mut two = free(2, taken).unwrap();
        two.sort();
        assert_eq!(two, ["noether", "turing"]);
        assert!(free(3, taken).unwrap_err().to_string().contains("only 2"));
        let drawn: HashSet<_> = (0..20).map(|_| free(5, |_| false).unwrap()).collect();
        assert!(drawn.len() > 1);
    }
}
