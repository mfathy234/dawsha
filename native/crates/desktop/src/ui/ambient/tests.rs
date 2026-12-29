use super::*;

fn key(light: bool, home: bool, mood: Mood) -> Key {
    let (base, main, second) = if light {
        ([0xdc, 0xe2, 0xdd], [24, 168, 116], [232, 133, 58])
    } else {
        ([0x0b, 0x0d, 0x0c], [47, 191, 138], [240, 138, 60])
    };
    Key {
        light,
        member: Member::Lantern,
        scene: Scene { home, mood },
        base,
        main,
        second,
    }
}

/// The picture stretched to `width` by `height` the way the window stretches it, rounded to bytes again.
fn stretched(small: &[u8], width: u32, height: u32) -> Vec<u8> {
    let at = |x: u32, y: u32, c: usize| f32::from(small[((y * WIDTH + x) * 4) as usize + c]);
    let mut out = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        let fy = ((y as f32 + 0.5) * HEIGHT as f32 / height as f32 - 0.5).max(0.0);
        let (y0, ty) = (fy.floor() as u32, fy.fract());
        let y1 = (y0 + 1).min(HEIGHT - 1);
        for x in 0..width {
            let fx = ((x as f32 + 0.5) * WIDTH as f32 / width as f32 - 0.5).max(0.0);
            let (x0, tx) = (fx.floor() as u32, fx.fract());
            let x1 = (x0 + 1).min(WIDTH - 1);
            for c in 0..3 {
                let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
                let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
                out.push((top * (1.0 - ty) + bottom * ty).round() as u8);
            }
        }
    }
    out
}

/// Every 16 by 16 block of the picture averages to the colour meant there. A banded picture is off by up to
/// half a step over whole blocks.
#[test]
fn the_light_falls_without_bands() {
    for (light, home, mood) in [
        (false, true, Mood::Calm),
        (false, true, Mood::Needs),
        (false, false, Mood::Quiet),
        (true, true, Mood::Calm),
        (true, false, Mood::Needs),
    ] {
        assert_no_bands(key(light, home, mood));
    }
    for member in Member::ALL.into_iter().filter(|m| *m != Member::Lantern) {
        for light in [false, true] {
            assert_no_bands(Key {
                member,
                ..key(light, true, Mood::Calm)
            });
        }
    }
}

fn assert_no_bands(key: Key) {
    const BLOCK: u32 = 16;
    let lamps = lamps(key);
    let small = pixels(key, WIDTH, HEIGHT);
    let mut worst = 0.0_f32;
    for by in 0..HEIGHT / BLOCK {
        for bx in 0..WIDTH / BLOCK {
            let (mut drawn, mut meant) = ([0.0_f32; 3], [0.0_f32; 3]);
            for y in by * BLOCK..(by + 1) * BLOCK {
                for x in bx * BLOCK..(bx + 1) * BLOCK {
                    let u = (x as f32 + 0.5) / WIDTH as f32;
                    let v = (y as f32 + 0.5) / HEIGHT as f32;
                    let ideal = shade(key, &lamps, u, v);
                    for c in 0..3 {
                        drawn[c] += f32::from(small[((y * WIDTH + x) * 4) as usize + c]);
                        meant[c] += ideal[c];
                    }
                }
            }
            for c in 0..3 {
                worst = worst.max((drawn[c] - meant[c]).abs() / (BLOCK * BLOCK) as f32);
            }
        }
    }
    assert!(worst < 0.2, "{key:?} is off by {worst} of a step");
}

#[test]
fn one_picture_is_kept_per_scene() {
    let calm = key(false, true, Mood::Calm);
    let first = picture_of(calm);
    let again = picture_of(calm);
    assert_eq!(first.id(), again.id());
    let needs = picture_of(key(false, true, Mood::Needs));
    assert_ne!(first.id(), needs.id());
}

/// With LANTERN_SHOTS set to a folder, writes every picture there at 1700 by 1050 to be looked at.
#[test]
fn pictures_for_looking_at() {
    let Some(folder) = std::env::var_os("LANTERN_SHOTS") else {
        return;
    };
    let folder = std::path::PathBuf::from(folder);
    for light in [false, true] {
        for home in [true, false] {
            for mood in [Mood::Calm, Mood::Needs, Mood::Quiet] {
                let small = pixels(key(light, home, mood), WIDTH, HEIGHT);
                let name = format!(
                    "light-{}-{}-{mood:?}.png",
                    if light { "light" } else { "dark" },
                    if home { "home" } else { "away" }
                );
                let file = std::fs::File::create(folder.join(name)).unwrap();
                let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), 1700, 1050);
                encoder.set_color(png::ColorType::Rgb);
                encoder.set_depth(png::BitDepth::Eight);
                let mut writer = encoder.write_header().unwrap();
                writer
                    .write_image_data(&stretched(&small, 1700, 1050))
                    .unwrap();
            }
        }
    }
}
