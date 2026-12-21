//! Sixel data draws six vertical pixels per column. Measure once before
//! allocating the raster. Repainting the same row also counts against the work limit.

use super::{MOST, Pixels};

type Rgba = [u8; 4];
const REGISTERS: usize = 256;
const DEFAULT: [[u8; 3]; 16] = [
    [0, 0, 0],
    [51, 51, 204],
    [204, 33, 33],
    [51, 204, 51],
    [204, 51, 204],
    [51, 204, 204],
    [204, 204, 51],
    [135, 135, 135],
    [66, 66, 66],
    [84, 84, 153],
    [153, 66, 66],
    [84, 153, 84],
    [153, 84, 153],
    [84, 153, 153],
    [153, 153, 84],
    [204, 204, 204],
];

fn color(space: usize, a: usize, b: usize, c: usize) -> Option<Rgba> {
    if b > 100 || c > 100 {
        return None;
    }
    let byte = |v| ((v * 255 + 50) / 100) as u8;
    match space {
        2 if a <= 100 => Some([byte(a), byte(b), byte(c), 255]),
        1 if a <= 360 => {
            let hue = ((a + 240) % 360) as f64 / 30.0;
            let light = b as f64 / 100.0;
            let chroma = c as f64 / 100.0 * light.min(1.0 - light);
            let channel = |offset: f64| {
                let k = (offset + hue) % 12.0;
                ((light - chroma * (k - 3.).min(9. - k).clamp(-1., 1.)) * 255.).round() as u8
            };
            Some([channel(0.), channel(8.), channel(4.), 255])
        }
        _ => None,
    }
}

fn number(input: &mut &[u8]) -> Option<usize> {
    let len = input.iter().take_while(|b| b.is_ascii_digit()).count();
    let value = std::str::from_utf8(&input[..len]).ok()?.parse::<u32>().ok()?;
    *input = &input[len..];
    Some(value as usize)
}

fn next(input: &mut &[u8]) -> Option<usize> {
    *input = input.strip_prefix(b";")?;
    number(input)
}

fn raster(mut input: &[u8], mut draw: impl FnMut(usize, usize, usize, u8, Rgba)) -> Option<(usize, usize)> {
    let mut palette = [[0, 0, 0, 255]; REGISTERS];
    for (slot, rgb) in palette.iter_mut().zip(DEFAULT) {
        slot[..3].copy_from_slice(&rgb);
    }
    let mut ink = [255; 4];
    let (mut x, mut y, mut width, mut height, mut declared) = (0usize, 0usize, 0usize, 0usize, 0usize);
    let mut budget = MOST * 2;
    while let Some((&b, rest)) = input.split_first() {
        input = rest;
        match b {
            b'"' => {
                number(&mut input)?;
                next(&mut input)?;
                width = width.max(next(&mut input)?);
                declared = next(&mut input)?;
                if width.checked_mul(declared)? > MOST {
                    return None;
                }
            }
            b'#' => {
                let register = palette.get_mut(number(&mut input)?)?;
                if input.starts_with(b";") {
                    *register = color(next(&mut input)?, next(&mut input)?, next(&mut input)?, next(&mut input)?)?;
                }
                ink = *register;
            }
            b'$' => x = 0,
            b'-' => {
                x = 0;
                y += 6;
            }
            b'!' | b'?'..=b'~' => {
                let (n, bits) = if b == b'!' {
                    let n = number(&mut input)?.max(1);
                    let (&data, rest) = input.split_first()?;
                    input = rest;
                    if !(b'?'..=b'~').contains(&data) {
                        return None;
                    }
                    (n, data - b'?')
                } else {
                    (1, b - b'?')
                };
                budget = budget.checked_sub(n)?;
                width = width.max(x + n);
                let rows = if declared > y { 6.min(declared - y) } else { 6 };
                height = height.max(y + rows);
                if width.checked_mul(height.max(declared))? > MOST {
                    return None;
                }
                draw(x, y, n, bits & ((1 << rows) - 1), ink);
                x += n;
            }
            0..=32 => {}
            _ => return None,
        }
    }
    (height > 0).then_some((width, height.max(declared)))
}

pub(super) fn decode(body: &[u8]) -> Option<Pixels> {
    let q = body.iter().position(|&b| b == b'q')?;
    let data = &body[q + 1..];
    let transparent = body[..q].split(|&b| b == b';').nth(1) == Some(b"1");
    let (w, h) = raster(data, |_, _, _, _, _| {})?;
    let mut rgba = vec![0; w * h * 4];
    if !transparent {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = 255;
        }
    }
    raster(data, |x, y, n, bits, ink| {
        for row in 0..6 {
            if bits & (1 << row) == 0 {
                continue;
            }
            let start = ((row + y) * w + x) * 4;
            for px in rgba[start..start + n * 4].as_chunks_mut::<4>().0 {
                px.copy_from_slice(&ink);
            }
        }
    })?;
    Some((w as u32, h as u32, rgba))
}
