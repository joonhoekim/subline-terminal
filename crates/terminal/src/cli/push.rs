//! `push`: a message sent to the user with the command of the settings (`push.command`).

use subline_terminal_proto::{self as proto, Notice, Pushed, Request};

use super::{
    Result,
    words::{Opt, options},
};

/// The words after `push`: `[--title T] TEXT...`, or `--test`.
pub fn words(words: &[&str]) -> Option<(String, String)> {
    let o = options(words, &[Opt::value(&["--title"]), Opt::flag(&["--test"])])?;
    let text = o.rest.join(" ");
    if o.has("--test") {
        return (o.rest.is_empty() && !o.has("--title")).then(|| ("subline-terminal".into(), "A test message: push.command works".into()));
    }
    (!text.trim().is_empty() && !o.rest[0].starts_with("--")).then(|| (o.value("--title").unwrap_or_default().to_owned(), text))
}

/// Sends `text`, once the command took it or it waits for its turn. The daemon that sends it is
/// started when none runs: the setting is often tried before any session is.
pub fn push((title, text): (String, String)) -> Result<()> {
    let from = proto::env::own_session();
    let request = Request::Push { title, text, from };
    match super::ask(&mut proto::client::connect_or_start(&proto::env::SessionEnv::default())?, &request, |notice| {
        if let Notice::Pushed(how) = notice { Some(how) } else { None }
    })? {
        Pushed::Sent => println!("sent"),
        Pushed::Later => println!("waiting: too many messages at once, and it goes with the others within a minute"),
        Pushed::Failed(why) => return Err(why.into()),
    }
    Ok(())
}
