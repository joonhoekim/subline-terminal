//! How the window is set to look: its scale and size, the font and the colours, a colour theme
//! or a font previewed, and the settings file opened and read again.

use super::*;

impl View {
    /// The output's scale changed: the buffer, the glyphs and the grid follow.
    pub fn set_scale(&mut self, scale: f64) {
        if scale == self.shared.scale || scale <= 0.0 {
            return;
        }
        self.shared.scale = scale;
        self.shared.out.push(Effect::Resized);
        self.set_font_size(self.font_size);
    }

    /// The topbar stands for the window's title bar, with `lead` logical pixels at its left kept
    /// for the window's own buttons; none when the window has a title bar of its own.
    pub fn set_title_lead(&mut self, lead: Option<f64>) {
        if lead != self.title_lead {
            self.title_lead = lead;
            self.changed();
        }
    }

    /// The window's new logical size: the grid follows.
    pub fn set_size(&mut self, size: (u32, u32)) {
        self.size = size;
        self.shared.out.push(Effect::Resized);
        self.fit();
        self.changed();
    }

    pub(super) fn set_font_size(&mut self, size: f32) {
        self.font_size = size.clamp(6.0, 72.0);
        self.shared.fonts.set_size(self.font_size * self.shared.scale as f32);
        self.fit();
        self.changed();
    }

    /// The settings file in the desktop's editor, made first if missing.
    pub(super) fn open_config_file(&mut self) {
        let path = config::path();
        if !path.exists() {
            let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
            let _ = std::fs::write(&path, "# subline-terminal's settings: `subline-terminal config schema` lists them.\n");
        }
        self.shared.open(&path.to_string_lossy());
    }

    /// The window's colours to every pane's session.
    pub(super) fn send_colors(&mut self) {
        let overlaid = self.page.is_some();
        for pane in self.panes.all.values_mut() {
            pane.send_colors(&self.shared, overlaid);
        }
    }

    /// The window in `color_theme`'s colours for now, or (none) in its own again.
    pub(super) fn preview(&mut self, color_theme: Option<color_themes::ColorTheme>) {
        let previewed = color_theme.and_then(|s| s.palette_of().ok());
        self.shared.palette = previewed.unwrap_or_else(|| self.shared.config.palette.clone());
        self.shared.palette.opacity = self.shared.config.palette.opacity;
    }

    /// The window's own colours again once no colour theme is being previewed (the list left
    /// another way than its Esc: another page, or the overlay closed).
    pub(super) fn preview_kept(&mut self) {
        if !self.page.as_ref().is_some_and(picker::Picker::previewing) {
            self.shared.palette = self.shared.config.palette.clone();
            self.font_kept();
        }
    }

    /// The settings' own font again, if another was being shown.
    pub(super) fn font_kept(&mut self) {
        if std::mem::take(&mut self.font_previewed) {
            let family = self.shared.config.font.clone();
            self.set_family(family.as_deref());
        }
    }

    /// The text in `family` (none: the system's), and the grid that fits in it.
    pub(super) fn set_family(&mut self, family: Option<&str>) {
        self.shared.fonts = Fonts::new(family, self.font_size * self.shared.scale as f32, self.shared.config.line_height);
        self.shared.fonts.set_ui(self.shared.config.ui_font.as_deref(), self.shared.config.ui_scale);
        self.shared.out.push(Effect::ForgetGlyphs);
        self.fit();
        self.changed();
    }

    /// The OS's light or dark mode, as the window reads it now: the colours are its colour
    /// theme's from here on, at once when it changed.
    pub fn set_appearance(&mut self, appearance: config::Appearance) {
        if appearance == self.shared.config.appearance {
            return;
        }
        self.shared.config.appearance = appearance;
        if let Some(page) = &mut self.page {
            page.set_appearance(appearance);
        }
        self.config_stamp.clear();
        self.reload();
    }

    /// The settings file changed, or the colour theme of one's own it names: what they say now,
    /// at once.
    pub(super) fn reload(&mut self) {
        // Taken before the files are read, with the theme they named last: a theme newly named
        // is read once more at the next look.
        let stamp = color_themes::stamp(self.shared.config.theme_in_use());
        if stamp == self.config_stamp {
            return;
        }
        self.config_stamp = stamp;
        let (mut config, warnings) = config::Config::load_in(self.shared.config.appearance);
        for w in &warnings {
            eprintln!("subline-terminal: {}: {w}", config::path().display());
        }
        if let Some(first) = warnings.first() {
            let file = config::path().file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            self.tell(format!("{file}: {first}"), Tone::Alarm, TOLD_FOR);
        }
        let old = &self.shared.config;
        if std::mem::take(&mut self.font_previewed) || config.font != old.font {
            self.shared.fonts = Fonts::new(config.font.as_deref(), self.font_size * self.shared.scale as f32, config.line_height);
            self.shared.out.push(Effect::ForgetGlyphs);
        }
        let size = if config.edition != old.edition || config.size != old.size { config.size } else { self.font_size };
        let wrap = (config.wrap != old.wrap).then_some(!config.wrap);
        if self.pointer.grab == Some(Grab::Edge) {
            config.sidebar_width = old.sidebar_width;
            config.ui_sidebar_width = old.ui_sidebar_width;
        }
        if config.style != old.style || !config.ui_motion {
            self.focus_transition = None;
        }
        let env = config.session_env() != old.session_env();
        let simple = config.simple != old.simple;
        if config.keys != old.keys || config.language != old.language {
            self.shared.out.push(Effect::Menu);
        }
        self.shared.fonts.set_ui(config.ui_font.as_deref(), config.ui_scale);
        self.shared.fonts.line = config.line_height;
        self.shared.palette = config.palette.clone();
        lang::set(lang::resolve(config.language));
        self.sidebar.list.set_keymap(&config.keys);
        self.sidebar.list.preview = config.preview_lines;
        if simple {
            self.sidebar.list.simple = config.simple;
        }
        if let Some(page) = &mut self.page {
            page.sync_edition(config.edition);
            page.style = config.style;
            page.set_keymap(&config.keys);
        }
        self.shared.config = config;
        // A theme tried out, or a colour being typed, stays shown over what the file says now.
        if let Some(again) = self.page.as_ref().and_then(picker::Picker::preview_again) {
            self.choose(again);
        }
        if env {
            self.send_env();
        }
        self.send_colors();
        if let Some(unwrap) = wrap {
            for pane in self.panes.all.values_mut() {
                pane.set_unwrap(&mut self.shared, unwrap);
            }
        }
        self.set_font_size(size);
        self.set_title();
    }
}
