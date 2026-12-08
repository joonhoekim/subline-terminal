//! A graphics command's keys (`a=T,f=100,…`).

/// A command's keys, 0 where it has none.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct Keys {
    pub(super) action: u8,
    pub(super) quiet: u32,
    pub(super) format: u32,
    pub(super) medium: u8,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) size: u32,
    pub(super) offset: u32,
    pub(super) id: u32,
    pub(super) number: u32,
    pub(super) placement: u32,
    pub(super) packed: u8,
    pub(super) more: bool,
    pub(super) cols: u32,
    pub(super) rows: u32,
    pub(super) stay: bool,
    pub(super) r#virtual: bool,
    pub(super) delete: u8,
}

impl Keys {
    pub(super) fn parse(control: &[u8]) -> Self {
        let mut keys = Self::default();
        for pair in control.split(|&b| b == b',') {
            let [key, b'=', value @ ..] = pair else { continue };
            let letter = value.first().copied().unwrap_or(0);
            let n = std::str::from_utf8(value).ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
            match key {
                b'a' => keys.action = letter,
                b'q' => keys.quiet = n,
                b'f' => keys.format = n,
                b't' => keys.medium = letter,
                b's' => keys.width = n,
                b'v' => keys.height = n,
                b'S' => keys.size = n,
                b'O' => keys.offset = n,
                b'i' => keys.id = n,
                b'I' => keys.number = n,
                b'p' => keys.placement = n,
                b'o' => keys.packed = letter,
                b'm' => keys.more = n == 1,
                b'c' => keys.cols = n,
                b'r' => keys.rows = n,
                b'C' => keys.stay = n == 1,
                b'U' => keys.r#virtual = n == 1,
                b'd' => keys.delete = letter,
                _ => {}
            }
        }
        keys
    }
}
