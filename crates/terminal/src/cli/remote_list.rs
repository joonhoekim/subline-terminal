//! `remote --list`: the machines a window can be opened on.

use std::{error::Error, time::UNIX_EPOCH};

use serde_json::json;
use subline_terminal_core::machines;
use subline_terminal_proto::remote::hosts::{self, Host, Version};

use super::words::{Opt, options};

/// The machines `words` names, else those reached before and those of ssh's settings: a line of
/// each, or with `--json` one JSON array. With `--check` each is reached first, and the code is
/// 1 when one was not. None when `words` is not how it is used.
pub fn list(words: &[&str]) -> Option<Result<i32, Box<dyn Error>>> {
    let o = options(words, &[Opt::flag(&["--json"]), Opt::flag(&["--check"])])?;
    if o.rest.iter().any(|name| name.starts_with('-') || name.is_empty()) {
        return None;
    }
    let names = if o.rest.is_empty() { machines::known(None) } else { o.rest.iter().map(|n| n.to_string()).collect() };
    let asked = o.has("--check").then(|| hosts::asked(&names));
    let all: Vec<_> = hosts::all_known(&names).into_iter().enumerate().map(|(i, host)| (host, asked.as_ref().map(|a| &a[i]))).collect();
    let missed = all.iter().any(|(_, asked)| asked.is_some_and(Result::is_err));
    if o.has("--json") {
        let all: Vec<_> = all.iter().map(|(host, asked)| told(host, *asked)).collect();
        println!("{}", serde_json::Value::from(all));
    } else {
        for (host, asked) in &all {
            println!("{}", line(host, *asked));
        }
    }
    Some(Ok(i32::from(missed)))
}

fn told(host: &Host, asked: Option<&Result<Version, String>>) -> serde_json::Value {
    let version = asked.map_or(host.version.as_ref(), |a| a.as_ref().ok());
    let mut told = json!({
        "host": host.name,
        "connected": host.connected,
        "reached": host.reached.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|t| t.as_secs()),
        "version": version.map(|v| &v.version),
        "protocol": version.map(|v| v.protocol),
        "compatible": version.map(Version::compatible),
    });
    if let Some(asked) = asked {
        told["reachable"] = asked.is_ok().into();
        told["error"] = asked.as_ref().err().map(String::as_str).into();
    }
    told
}

/// `HOST`, how it stands and the version there, apart by tabs.
fn line(host: &Host, asked: Option<&Result<Version, String>>) -> String {
    let state = match asked {
        Some(Err(why)) => why.as_str(),
        Some(Ok(_)) => "reachable",
        None if host.connected => "connected",
        None if host.reached.is_some() => "reached before",
        None => "in ssh's settings",
    };
    let version = asked.map_or(host.version.as_ref(), |a| a.as_ref().ok());
    let version = version.map_or_else(String::new, |v| if v.compatible() { v.version.clone() } else { format!("{} (another protocol)", v.version) });
    format!("{}\t{state}\t{version}", host.name).trim_end().to_owned()
}
