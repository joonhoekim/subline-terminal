//! subline-terminal-gateway: the sessions on a page for a phone's browser. `subline-terminal
//! serve` starts it; it never runs otherwise. The page and what it may do are in
//! `docs/design/web.md`.

mod access;
mod asks;
mod changes;
mod files;
mod page;
mod qr;
mod secret;
mod server;
mod store;
mod terminal;
mod unread;
mod work;

use std::{
    io::{self, IsTerminal},
    net::{IpAddr, Ipv4Addr, SocketAddr},
    process::ExitCode,
};

use access::Origin;
use store::{IN_LINK, LINK_LASTS, May, Server, Store, now_ms};

const PORT: u16 = 7780;

/// What the words of the command line ask for.
#[derive(Debug, PartialEq)]
enum Asked {
    Serve {
        listen: SocketAddr,
        origins: Vec<Origin>,
        may: May,
    },
    /// A link for a device that may do this; none: all the server lets.
    Pair(Option<May>),
    Devices,
    Revoke(u32),
    RevokeAll,
}

/// `ADDRESS`, `ADDRESS:PORT` or `PORT`: an address of one interface, as one that means all of
/// them opens the page to networks nobody thought of.
fn listen(text: &str) -> Result<SocketAddr, String> {
    let at = match (text.parse::<SocketAddr>(), text.parse::<IpAddr>(), text.parse::<u16>()) {
        (Ok(at), ..) => at,
        (_, Ok(ip), _) => SocketAddr::new(ip, PORT),
        (.., Ok(port)) => SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port),
        _ => return Err(format!("not an address to listen on: {text} (127.0.0.1, 100.64.0.7:7780, 7780)")),
    };
    if at.ip().to_canonical().is_unspecified() {
        return Err(format!("{} is every network of this machine: name the address of one", at.ip()));
    }
    Ok(at)
}

fn read(words: &[&str]) -> Result<Asked, String> {
    match words {
        ["pair"] => return Ok(Asked::Pair(None)),
        ["pair", "--read-only"] => return Ok(Asked::Pair(Some(May::default()))),
        ["pair", what @ ..] if what.iter().all(|w| matches!(*w, "--input" | "--answer" | "--start")) => {
            let has = |word| what.contains(&word);
            return Ok(Asked::Pair(Some(May { input: has("--input"), answer: has("--answer"), start: has("--start") })));
        }
        ["devices"] => return Ok(Asked::Devices),
        ["revoke", "--all"] => return Ok(Asked::RevokeAll),
        ["revoke", id] => return id.parse().map(Asked::Revoke).map_err(|_| format!("not a device's number: {id} (`serve devices` lists them)")),
        _ => {}
    }
    let (mut at, mut origins, mut may) = (None, Vec::new(), May::default());
    let mut words = words.iter();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("{word} takes a value"));
        match *word {
            "--input" => may.input = true,
            "--answer" => may.answer = true,
            "--start" => may.start = true,
            "--listen" if at.is_none() => at = Some(listen(value()?)?),
            "--origin" => {
                let text = value()?;
                origins.push(Origin::parse(text).ok_or(format!("not an origin: {text} (https://NAME or https://NAME:PORT)"))?);
            }
            _ => return Err(format!("serve does not take {word} here")),
        }
    }
    Ok(Asked::Serve { listen: at.unwrap_or(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), PORT)), origins, may })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let asked = match read(&words) {
        Ok(asked) => asked,
        Err(why) => {
            eprintln!("subline-terminal: {why}\n`subline-terminal help serve` says what it takes");
            return ExitCode::from(2);
        }
    };
    match done(asked) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("subline-terminal: {e}");
            ExitCode::FAILURE
        }
    }
}

fn done(asked: Asked) -> io::Result<()> {
    let store = Store::open()?;
    match asked {
        Asked::Serve { listen, origins, may } => serve(store, listen, origins, may),
        Asked::Pair(asked) => {
            let server = store.server()?.ok_or_else(|| io::Error::other("no page is served: `subline-terminal serve` starts one"))?;
            let may = asked.unwrap_or(server.may);
            if may != may.and(server.may) {
                let missing = match (may.input && !server.may.input, may.answer && !server.may.answer) {
                    (true, _) => "--input",
                    (_, true) => "--answer",
                    _ => "--start",
                };
                return Err(io::Error::other(format!("the page is served without {missing}: end it and start it with that first")));
            }
            invite(&store, &server, may)
        }
        Asked::Devices => {
            for d in store.devices()? {
                let days = |ms: u64| ms / (24 * 3600 * 1000);
                let may = if d.may == May::default() { "reads".to_owned() } else { listed(&d.may.words()) };
                println!(
                    "{}\t{}\t{may}\tseen {} ago\t{} days left",
                    d.id,
                    d.name,
                    ago(now_ms().saturating_sub(d.seen_ms)),
                    days(d.expires_ms.saturating_sub(now_ms()))
                );
            }
            Ok(())
        }
        Asked::Revoke(id) => match store.revoke(id)? {
            true => Ok(()),
            false => Err(io::Error::other(format!("no device {id}"))),
        },
        Asked::RevokeAll => store.revoke_all().map(|n| println!("{n} devices revoked")),
    }
}

fn ago(ms: u64) -> String {
    match ms / 60_000 {
        m if m < 60 => format!("{m}min"),
        m if m < 48 * 60 => format!("{}h", m / 60),
        m => format!("{}d", m / (24 * 60)),
    }
}

/// `a, b and c`.
fn listed(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// Prints a new link to the page of `server`, that lets one device in.
fn invite(store: &Store, server: &Server, may: May) -> io::Result<()> {
    let link = format!("{}/{IN_LINK}{}", server.url, store.link(may)?);
    if !io::stdout().is_terminal() {
        println!("{link}");
    } else {
        // Marked as a link of its own, it is known in a session however it is wrapped: a page
        // does not show it (`changes.rs`).
        println!("\x1b]8;;{link}\x1b\\{link}\x1b]8;;\x1b\\");
        println!();
        qr::rows(&link).into_iter().flatten().for_each(|row| println!("{row}"));
        println!();
    }
    let more = [(may.input, "type into them"), (may.answer, "answer what agents ask"), (may.start, "start agents in the projects you allowed")];
    let may: Vec<_> = [(true, "read the sessions")].into_iter().chain(more).filter(|(may, _)| *may).map(|(_, words)| words).collect();
    let may = listed(&may);
    println!("One device may open it within {} minutes, and then {may}.", LINK_LASTS.as_secs() / 60);
    Ok(())
}

fn serve(store: Store, listen: SocketAddr, origins: Vec<Origin>, may: May) -> io::Result<()> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind(listen).await.map_err(|e| io::Error::new(e.kind(), format!("cannot listen on {listen}: {e}")))?;
        let at = listener.local_addr()?;
        let url = origins.first().map_or_else(|| format!("http://{at}"), |o| o.as_str().to_owned());
        let served = Server { url, may };
        let Some(_held) = store.serve(served.clone())? else {
            return Err(io::Error::other("a page is served already: `subline-terminal serve pair` lets another device in"));
        };
        println!("Serving the sessions on {at} until this command ends (Ctrl+C).");
        if may == May::default() {
            println!("Devices only read: start it with --input to let them type and send files, with --answer to let them answer what agents ask, with --start to let them start agents.");
        }
        let local = at.ip().to_canonical().is_loopback();
        if local && origins.is_empty() {
            println!("Only this machine reaches it. From a phone, carry the port over ssh first: ssh -L {0}:{at} HOST", at.port());
        }
        if !local && !origins.iter().any(Origin::secure) {
            eprintln!("subline-terminal: {at} is spoken to without TLS: on a network that does not encrypt by itself (a VPN does), others read and type too");
        }
        println!();
        invite(&store, &served, may)?;
        let server = server::Server::new(store, may, origins)?;
        if may.answer && !server.terminal.holds_requests().await {
            println!("Agents hold no requests while agents.hold_permissions is off: turn it on in the settings to answer them.");
        }
        if may.start
            && let Err(why) = server.terminal.projects().await
        {
            println!("Nothing can be started from a phone yet: {}", why.said());
        }
        tokio::select! {
            served = server.run(listener) => served,
            () = ended() => Ok(()),
        }
    })
}

/// Ctrl+C, or being told to end.
async fn ended() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let (Ok(mut term), Ok(mut hangup)) = (signal(SignalKind::terminate()), signal(SignalKind::hangup())) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
                _ = hangup.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_listens_on_this_machine_alone_unless_told() {
        let of = |words: &[&str]| match read(words) {
            Ok(Asked::Serve { listen, may, .. }) => (listen.to_string(), may.input),
            other => panic!("{other:?}"),
        };
        assert_eq!(of(&[]), ("127.0.0.1:7780".into(), false));
        assert_eq!(of(&["--listen", "8000", "--input"]), ("127.0.0.1:8000".into(), true));
        assert_eq!(of(&["--listen", "100.64.0.7"]).0, "100.64.0.7:7780");
        assert_eq!(of(&["--listen", "[fd00::1]:80"]).0, "[fd00::1]:80");
        for all in ["0.0.0.0", "[::]:7780", "::", "::ffff:0.0.0.0"] {
            assert!(read(&["--listen", all]).unwrap_err().contains("every network"), "{all}");
        }
    }

    #[test]
    fn words_it_does_not_know_are_refused() {
        assert_eq!(read(&["revoke", "3"]), Ok(Asked::Revoke(3)));
        let pair = |words: &[&str]| match read(&[&["pair"], words].concat()) {
            Ok(Asked::Pair(may)) => may.map(|m| (m.input, m.answer, m.start)),
            other => panic!("{other:?}"),
        };
        assert_eq!((pair(&[]), pair(&["--read-only"]), pair(&["--input"])), (None, Some((false, false, false)), Some((true, false, false))));
        assert_eq!((pair(&["--answer"]), pair(&["--answer", "--input"])), (Some((false, true, false)), Some((true, true, false))));
        assert_eq!(pair(&["--start"]), Some((false, false, true)));
        assert!(matches!(read(&["--answer"]), Ok(Asked::Serve { may: May { input: false, answer: true, start: false }, .. })), "neither brings the other");
        for words in [
            &["--imput"][..],
            &["pair", "x"],
            &["pair", "--read-only", "--answer"],
            &["revoke"],
            &["revoke", "x"],
            &["--listen"],
            &["--listen", "host"],
            &["--origin", "box"],
            &["devices", "x"],
        ] {
            assert!(read(words).is_err(), "{words:?}");
        }
    }
}
