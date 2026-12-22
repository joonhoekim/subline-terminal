//! `remote HOST --ports`, `--forward` and `--stop`: the ports of another machine's sessions, and
//! those opened on this machine.

use std::{error::Error, io::Read};

use serde_json::json;
use subline_terminal_proto::remote::{self, ports};

use super::words::{Opt, options};

type Ended = Result<i32, Box<dyn Error>>;

/// What listens on `host` and what is open here: a line of each, or with `--json` one object.
/// None when `words` is not how it is used, as with the others.
pub fn list(host: &str, words: &[&str]) -> Option<Ended> {
    let o = options(words, &[Opt::flag(&["--json"])]).filter(|o| o.rest.is_empty())?;
    Some(told(host, o.has("--json")))
}

fn told(host: &str, as_json: bool) -> Ended {
    let mut now = ports::now(host);
    if !now.told {
        remote::reach(host)?;
        now = ports::looked(host)?;
    }
    let local = |port: u16| now.forwards.iter().find(|f| f.port == port).filter(|f| f.up).map(|f| f.local);
    if as_json {
        let listening: Vec<_> = now.listening.iter().map(|l| json!({ "port": l.port, "session": l.session, "local": local(l.port) })).collect();
        let forwards: Vec<_> = now.forwards.iter().map(|f| json!({ "port": f.port, "local": f.local, "up": f.up })).collect();
        println!("{}", json!({ "listening": listening, "forwards": forwards }));
        return Ok(0);
    }
    for l in &now.listening {
        println!("{}\t{}\t{}", l.port, l.session, local(l.port).map_or_else(String::new, |local| format!("localhost:{local}")));
    }
    for f in now.forwards.iter().filter(|f| !now.listening.iter().any(|l| l.port == f.port)) {
        println!("{}\t\tlocalhost:{}{}", f.port, f.local, if f.up { "" } else { " (disconnected)" });
    }
    Ok(0)
}

fn port(word: &str) -> Option<u16> {
    word.parse().ok().filter(|port| *port > 0)
}

/// Port `there` of `host` open here until this command ends.
pub fn forward(host: &str, there: &str, words: &[&str]) -> Option<Ended> {
    let there = port(there)?;
    let o = options(words, &[Opt::value(&["--local"])]).filter(|o| o.rest.is_empty())?;
    let here = o.value("--local").map_or(Some(there), port)?;
    Some((|| {
        remote::reach(host)?;
        let (local, mut held) = ports::forward(host, there, here, true)?;
        println!("localhost:{local}");
        // The relay says nothing more: what is read is its end.
        let _ = held.read(&mut [0]);
        Err(format!("port {there} of {host} is open here no more").into())
    })())
}

pub fn stop(host: &str, there: &str) -> Option<Ended> {
    let there = port(there)?;
    Some(ports::stop(host, there).map(|()| 0).map_err(Into::into))
}
