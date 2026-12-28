//! Checks with numbers whether you can always see who you're fighting.
//!
//! The same fight gets filmed twice, once with the spiders and once without.
//! Where both films look alike, something covers a spider or it has the same
//! color as what's behind it. This compares the two and lists every picture
//! where a living spider or its blade gets lost. How to run it is in DESIGN.md.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageSampler, ImageType};
use bevy::prelude::*;
use std::fmt::Write;
use std::path::Path;

/// Where a spider is in a picture, in pixels.
pub struct Mark {
    pub player: usize,
    pub body: Vec2,
    pub radius: f32,
    pub blade: [Vec2; 2],
    pub width: f32,
}

/// The file in a film's folder that says where everyone is.
pub const MARKS: &str = "spiders.csv";
/// How different two colors have to be to tell them apart in a fight, in steps
/// of the CIELAB color space. 2 is just visible side by side, and black and
/// white are 100 apart.
const DIFFERENT: f32 = 25.0;
/// How much of a body or blade has to stand out.
const ENOUGH: f32 = 0.5;

impl Mark {
    /// One line of the file.
    pub fn line(&self, picture: u32) -> String {
        let [from, to] = self.blade;
        let numbers =
            [self.body.x, self.body.y, self.radius, from.x, from.y, to.x, to.y, self.width];
        let mut line = format!("{picture},{}", self.player);
        for number in numbers {
            // Writing into a string can't fail.
            let _ = write!(line, ",{number:.2}");
        }
        line + "\n"
    }

    fn read(line: &str) -> Option<(u32, Mark)> {
        let mut parts = line.split(',');
        let picture = parts.next()?.parse().ok()?;
        let player = parts.next()?.parse().ok()?;
        let mut next = || parts.next()?.parse::<f32>().ok();
        let mut point = || Some(Vec2::new(next()?, next()?));
        let body = point()?;
        let radius_and_x = point()?;
        let y_and_x = point()?;
        let y_and_width = point()?;
        let mark = Mark {
            player,
            body,
            radius: radius_and_x.x,
            blade: [Vec2::new(radius_and_x.y, y_and_x.x), Vec2::new(y_and_x.y, y_and_width.x)],
            width: y_and_width.y,
        };
        Some((picture, mark))
    }

    /// The pixels of the body.
    fn body(&self) -> Vec<Vec2> {
        let reach = self.radius.ceil() as i32;
        let grid = (-reach..=reach).flat_map(|y| (-reach..=reach).map(move |x| (x, y)));
        grid.map(|(x, y)| Vec2::new(x as f32, y as f32))
            .filter(|spot| spot.length() <= self.radius)
            .map(|spot| self.body + spot)
            .collect()
    }

    /// Pixels along the middle of the blade, without its ends.
    fn blade(&self) -> Vec<Vec2> {
        let [from, to] = self.blade;
        let across = (to - from).perp().normalize_or_zero() * self.width * 0.25;
        let steps = from.distance(to).ceil().max(1.0) as i32;
        (steps / 10..=steps * 9 / 10)
            .flat_map(|i| {
                let at = from.lerp(to, i as f32 / steps as f32);
                [at - across, at, at + across]
            })
            .collect()
    }
}

/// Compares two films of the same fight and says how clear it was.
pub fn judge(with: &Path, without: &Path) -> Result<String, String> {
    let file = with.join(MARKS);
    let lines = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let marks: Vec<_> = lines.lines().filter_map(Mark::read).collect();
    let mut report = String::new();
    let (mut bodies, mut blades) = (Tally::default(), Tally::default());
    let mut open: Option<(u32, Picture, Picture)> = None;
    for (number, mark) in &marks {
        if open.as_ref().is_none_or(|(now, ..)| now != number) {
            let name = format!("{number:05}.png");
            let both = (Picture::open(&with.join(&name)), Picture::open(&without.join(&name)));
            // The last pictures of a film can be missing in one of the two.
            open = if let (Ok(a), Ok(b)) = both { Some((*number, a, b)) } else { None };
        }
        let Some((_, a, b)) = &open else { continue };
        for (spots, tally, name) in
            [(mark.body(), &mut bodies, "body"), (mark.blade(), &mut blades, "blade")]
        {
            let Some(clear) = share_that_differs(a, b, &spots) else { continue };
            tally.add(mark.player, clear);
            if clear < ENOUGH {
                let _ = writeln!(
                    report,
                    "picture {number}: player {} {name} {:.0}% clear",
                    mark.player + 1,
                    clear * 100.0
                );
            }
        }
    }
    if bodies.seen == 0 {
        return Err("The two folders have no pictures in common".into());
    }
    let _ = writeln!(report, "Bodies: {}", bodies.sum_up());
    let _ = writeln!(report, "Blades: {}", blades.sum_up());
    Ok(report)
}

/// Counts for one kind of thing.
#[derive(Default)]
struct Tally {
    seen: u32,
    lost: u32,
    sum: f32,
    worst_run: u32,
    runs: [u32; 8],
}

impl Tally {
    fn add(&mut self, player: usize, clear: f32) {
        self.seen += 1;
        self.sum += clear;
        let Some(run) = self.runs.get_mut(player) else { return };
        *run = if clear < ENOUGH { *run + 1 } else { 0 };
        self.lost += u32::from(clear < ENOUGH);
        self.worst_run = self.worst_run.max(*run);
    }

    fn sum_up(&self) -> String {
        let all = self.seen.max(1) as f32;
        format!(
            "lost in {} of {} looks ({:.1}%), {:.0}% clear on average, longest loss {} pictures",
            self.lost,
            self.seen,
            100.0 * self.lost as f32 / all,
            100.0 * self.sum / all,
            self.worst_run
        )
    }
}

/// How much of these spots looks different in the two pictures. Nothing if
/// most of them are outside the picture.
fn share_that_differs(a: &Picture, b: &Picture, spots: &[Vec2]) -> Option<f32> {
    let pairs: Vec<_> =
        spots.iter().filter_map(|at| Some((a.color(*at)?, b.color(*at)?))).collect();
    if pairs.len() * 2 < spots.len() || pairs.is_empty() {
        return None;
    }
    let differ = pairs.iter().filter(|(a, b)| a.distance(*b) >= DIFFERENT).count();
    Some(differ as f32 / pairs.len() as f32)
}

struct Picture {
    size: UVec2,
    bytes: Vec<u8>,
}

impl Picture {
    fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let image = Image::from_buffer(
            &bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::Default,
            RenderAssetUsages::default(),
        );
        let image = image.map_err(|error| error.to_string())?;
        let size = image.size();
        Ok(Picture { size, bytes: image.data.ok_or("An empty picture")? })
    }

    fn color(&self, at: Vec2) -> Option<Vec3> {
        if at.x < 0.0 || at.y < 0.0 || at.x >= self.size.x as f32 || at.y >= self.size.y as f32 {
            return None;
        }
        let first = (at.y as usize * self.size.x as usize + at.x as usize) * 4;
        let [red, green, blue] = *self.bytes.get(first..first + 3)?.as_array()?;
        Some(lab([red, green, blue]))
    }
}

/// Color as people see it: brightness, green to red, and blue to yellow.
fn lab(color: [u8; 3]) -> Vec3 {
    let [red, green, blue] = color.map(|part| {
        let part = f32::from(part) / 255.0;
        if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
    });
    let x = (0.4124 * red + 0.3576 * green + 0.1805 * blue) / 0.9505;
    let y = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let z = (0.0193 * red + 0.1192 * green + 0.9505 * blue) / 1.089;
    let [x, y, z] =
        [x, y, z].map(|t: f32| if t > 0.008856 { t.cbrt() } else { 7.787 * t + 16.0 / 116.0 });
    Vec3::new(116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(color: [u8; 3]) -> Picture {
        let bytes = (0..40 * 40).flat_map(|_| [color[0], color[1], color[2], 255]).collect();
        Picture { size: UVec2::splat(40), bytes }
    }

    fn mark() -> Mark {
        let blade = [Vec2::new(12.0, 20.0), Vec2::new(34.0, 20.0)];
        Mark { player: 2, body: Vec2::new(12.0, 20.0), radius: 6.0, blade, width: 3.0 }
    }

    #[test]
    fn a_mark_survives_the_file() {
        let (picture, read) = Mark::read(mark().line(31).trim()).unwrap();
        assert_eq!((picture, read.player, read.body), (31, 2, mark().body));
        assert_eq!((read.radius, read.blade, read.width), (6.0, mark().blade, 3.0));
        assert!(Mark::read("1,2,3").is_none());
    }

    #[test]
    fn only_a_real_difference_counts() {
        let (dark, bright) = (plain([20, 16, 50]), plain([250, 140, 20]));
        let spots = mark().body();
        assert_eq!(share_that_differs(&dark, &bright, &spots), Some(1.0));
        assert_eq!(share_that_differs(&bright, &plain([240, 135, 25]), &spots), Some(0.0));
        assert_eq!(share_that_differs(&dark, &bright, &[Vec2::splat(-9.0)]), None);
    }

    #[test]
    fn black_and_white_are_a_hundred_apart() {
        assert!((lab([255; 3]).distance(lab([0; 3])) - 100.0).abs() < 0.5);
    }
}
