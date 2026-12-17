//! Feed the window the sessions of a fixed workspace. Each pane asks for the grid that fits
//! the current settings, exactly as it does when restoring a window from the daemon.

use std::{
    cell::RefCell,
    error::Error,
    fs::File,
    io::{self, BufWriter},
    path::{Path, PathBuf},
    rc::Rc,
    time::{Duration, Instant},
};

use subline_terminal_core::{
    bindings::Action,
    config::{Appearance, Config},
    keys::{Key, Keysym},
    start::Start,
    view::{Abilities, ConnId, ConnKind, Connector, Effect, View},
};
use subline_terminal_proto::{self as proto, Notice, Request, env::SessionEnv};

use super::{content, render::Renderer};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Default)]
struct Workspace(Rc<RefCell<Vec<(ConnKind, proto::Stream)>>>);

impl Connector for Workspace {
    fn connect(&mut self, kind: ConnKind, _: &SessionEnv) -> io::Result<proto::Stream> {
        let (ours, theirs) = proto::Stream::pair()?;
        theirs.set_read_timeout(Some(Duration::from_secs(1)))?;
        self.0.borrow_mut().push((kind, theirs));
        Ok(ours)
    }

    fn client_of_running_daemon(&self, _: &Path) -> Option<PathBuf> {
        None
    }
    fn machine(&self) -> Option<String> {
        None
    }
    fn machines(&self) -> Vec<String> {
        Vec::new()
    }
    fn reacher(&self, _: &str) -> Box<dyn FnOnce() -> std::result::Result<(), String> + Send> {
        Box::new(|| Err("offline".into()))
    }
}

fn window(start: Start, config: Config, size: (u32, u32), scale: f64) -> Result<(View, ConnId)> {
    let workspace = Workspace::default();
    let mut view = View::new(start, config, Box::new(workspace.clone()), Abilities::default(), size)?;
    view.set_scale(scale);
    view.set_size(size);
    view.focus(true);
    let mut studio = None;
    let mut index = 0;
    loop {
        let effects = view.effects();
        if effects.is_empty() {
            break;
        }
        for effect in effects {
            let id = match effect {
                Effect::Listen(id, _) => id,
                Effect::Topbar(shown) => {
                    view.set_title_lead(shown.then_some(80.0));
                    continue;
                }
                _ => continue,
            };
            let mut connections = workspace.0.borrow_mut();
            let (kind, stream) = &mut connections[index];
            index += 1;
            let attachment = if *kind == ConnKind::Window {
                None
            } else {
                loop {
                    match proto::read(stream)? {
                        Some(Request::Attach { name, size }) => break Some((name, size)),
                        Some(_) => (),
                        None => return Err("pane closed before attaching".into()),
                    }
                }
            };
            drop(connections);
            if let Some((name, size)) = attachment {
                if name == "studio" {
                    studio = Some(id);
                }
                let screen = content::screen(&name, size);
                view.heard(id, Some(Notice::Attached { name }));
                view.heard(id, Some(Notice::Screen(screen)));
            } else {
                view.heard(id, Some(Notice::Sessions(content::sessions())));
            }
        }
    }
    Ok((view, studio.ok_or("studio was not attached")?))
}

fn split() -> Start {
    Start::from_words(&["restore", "bsp", "row", "2", "58", "pane", "studio", "42", "column", "2", "1", "pane", "build", "1", "pane", "review"]).unwrap()
}

fn save(view: &mut View, renderer: &mut Renderer, path: &Path) -> Result<()> {
    let size = view.buffer_size();
    let rgba = renderer.snapshot(size, |atlas, texture| view.frame(atlas, texture)).ok_or("Metal could not draw the frame")?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), size.0 as u32, size.1 as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_compression(png::Compression::Fast);
    let mut png = encoder.write_header()?;
    png.write_image_data(&rgba)?;
    png.finish()?;
    Ok(())
}

pub(super) fn run() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [out, w, h, scale, mode] = args.as_slice() else { return Err("use tools/design-lab.py".into()) };
    let (out, size, scale) = (Path::new(out), (w.parse()?, h.parse()?), scale.parse()?);
    let (_, warnings) = Config::load();
    if !warnings.is_empty() {
        return Err(warnings.join("\n").into());
    }
    let config = Config::for_window(match mode.as_str() {
        "light" => Appearance::Light,
        "dark" => Appearance::Dark,
        "neutral" => Appearance::Unknown,
        _ => return Err("unknown appearance".into()),
    });
    let mut renderer = Renderer::new()?;
    let (mut single, studio) = window(Start::Attach("studio".into()), config.clone(), size, scale)?;
    save(&mut single, &mut renderer, &out.join("sessions.png"))?;
    single.act(Action::Palette);
    save(&mut single, &mut renderer, &out.join("commands.png"))?;
    single.act(Action::History);
    single.heard(studio, Some(Notice::History(content::history())));
    save(&mut single, &mut renderer, &out.join("history.png"))?;
    let search = if config.text_of("ui.edition").as_deref() == Some("custom") { "ui.style" } else { "ui.edition" };
    let (mut panes, _) = window(split(), config.clone(), size, scale)?;
    let start = Instant::now();
    panes.animate(start);
    let settled = start + Duration::from_secs(1);
    panes.animate(settled);
    save(&mut panes, &mut renderer, &out.join("panes.png"))?;
    panes.act(Action::OpenConfig);
    panes.input_method(String::new(), Some(search.into()));
    save(&mut panes, &mut renderer, &out.join("settings.png"))?;
    if search != "ui.edition" {
        for _ in search.chars() {
            panes.key(&Key { keysym: Keysym::BackSpace, utf8: None }, Default::default());
        }
        panes.input_method(String::new(), Some("ui.edition".into()));
    }
    panes.key(&Key { keysym: Keysym::Return, utf8: None }, Default::default());
    save(&mut panes, &mut renderer, &out.join("editions.png"))?;

    let (mut focus, _) = window(split(), config, size, scale)?;
    focus.act(Action::NextPane);
    for ms in [0, 90, 180, 320] {
        focus.animate(settled + Duration::from_millis(ms));
        save(&mut focus, &mut renderer, &out.join(format!("focus-{ms}.png")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use subline_terminal_core::scene::{Atlas, Texture};

    struct Offscreen;
    impl Texture for Offscreen {
        fn upload(&mut self, _: i32, _: i32, _: i32, _: i32, _: &[u8]) {}
        fn clear(&mut self) {}
    }

    #[test]
    fn the_split_scene_draws_three_distinct_pane_grids_at_either_scale() {
        for scale in [1, 2] {
            let (mut view, _) = window(split(), Config::default(), (1024, 594), f64::from(scale)).unwrap();
            assert_eq!(view.buffer_size(), (1024 * scale, 594 * scale));
            let frame = view.frame(&mut Atlas::default(), &mut Offscreen);
            let grids = frame.passes().filter_map(|p| p.clip).collect::<HashSet<_>>();
            assert_eq!(grids.len(), 3, "{grids:?}");
        }
    }
}
