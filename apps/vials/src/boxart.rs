//! Game covers as boxes: a cover turned a little to the side with its spine showing, like a game box on a shelf.
//! GPUI draws pictures flat (it has no perspective), so the box is rendered here once per cover, on the CPU, into
//! a transparent PNG that is kept in a cache folder. The vial then shows that picture.
//!
//! The box is a front face and a left side (the spine) in 3D, turned about its vertical axis and seen in
//! perspective. Every output pixel is mapped back onto the face it falls on (a homography per face), and the
//! cover is sampled there. The spine shows the cover's left edge, darker. Everything but `cached` is pure.

use std::path::{Path, PathBuf};

use image::{imageops, Rgba, RgbaImage};

/// Changes when the look of the boxes changes, so old pictures in the cache are not used.
const LOOK: u32 = 5;
/// How far the box is turned, in degrees: as it stands on the shelf first, then step by step toward the viewer.
/// The vial fades from one to the next while the pointer is over a box. All are drawn on one canvas, so they line up.
pub const TURNS: [f32; 7] = [18.0, 15.3, 12.7, 10.0, 7.3, 4.7, 2.0];
/// How many pictures make up the turn.
pub const FRAMES: usize = TURNS.len();
/// How deep the box is, as a part of its width.
const DEPTH: f32 = 0.3;
/// How far the eye is from the box, in box widths (closer: stronger perspective).
const EYE: f32 = 2.7;
/// How far to the left of the box the eye is, in box widths: seen a little from the side, as on a shelf, so the
/// spine shows.
const EYE_LEFT: f32 = 0.55;
/// How tall the pictures are in the tests and the preview, in pixels. The vial asks for the size it draws them at
/// (GPUI scales pictures without smoothing, so a picture much larger than drawn shimmers while it moves).
#[cfg(test)]
const HEIGHT: u32 = 480;
/// Samples per pixel along each axis (smooth edges).
const SAMPLES: u32 = 3;

type Point2 = (f32, f32);

/// A projective map from the unit square onto a quadrilateral, and back.
struct Homography {
    /// Row-major 3x3, square to quad (only the tests go this way).
    #[cfg_attr(not(test), allow(dead_code))]
    m: [f32; 9],
    /// Its inverse, quad to square.
    inv: [f32; 9],
}

impl Homography {
    /// The map that sends (0,0), (1,0), (1,1), (0,1) to `q[0]`..`q[3]`.
    fn square_to(q: [Point2; 4]) -> Option<Homography> {
        let [(x0, y0), (x1, y1), (x2, y2), (x3, y3)] = q;
        let (sx, sy) = (x0 - x1 + x2 - x3, y0 - y1 + y2 - y3);
        let (g, h) = if sx.abs() < 1e-9 && sy.abs() < 1e-9 {
            (0.0, 0.0)
        } else {
            let (dx1, dx2, dy1, dy2) = (x1 - x2, x3 - x2, y1 - y2, y3 - y2);
            let den = dx1 * dy2 - dx2 * dy1;
            if den.abs() < 1e-12 {
                return None;
            }
            ((sx * dy2 - dx2 * sy) / den, (dx1 * sy - sx * dy1) / den)
        };
        let m = [x1 - x0 + g * x1, x3 - x0 + h * x3, x0, y1 - y0 + g * y1, y3 - y0 + h * y3, y0, g, h, 1.0];
        let inv = invert(&m)?;
        Some(Homography { m, inv })
    }

    /// Where a point of the quad lies in the square.
    fn back(&self, p: Point2) -> Point2 {
        let m = &self.inv;
        let w = m[6] * p.0 + m[7] * p.1 + m[8];
        ((m[0] * p.0 + m[1] * p.1 + m[2]) / w, (m[3] * p.0 + m[4] * p.1 + m[5]) / w)
    }

    #[cfg(test)]
    fn forward(&self, p: Point2) -> Point2 {
        let m = &self.m;
        let w = m[6] * p.0 + m[7] * p.1 + m[8];
        ((m[0] * p.0 + m[1] * p.1 + m[2]) / w, (m[3] * p.0 + m[4] * p.1 + m[5]) / w)
    }
}

fn invert(m: &[f32; 9]) -> Option<[f32; 9]> {
    let det = m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6]) + m[2] * (m[3] * m[7] - m[4] * m[6]);
    if det.abs() < 1e-12 {
        return None;
    }
    let d = 1.0 / det;
    Some([
        (m[4] * m[8] - m[5] * m[7]) * d,
        (m[2] * m[7] - m[1] * m[8]) * d,
        (m[1] * m[5] - m[2] * m[4]) * d,
        (m[5] * m[6] - m[3] * m[8]) * d,
        (m[0] * m[8] - m[2] * m[6]) * d,
        (m[2] * m[3] - m[0] * m[5]) * d,
        (m[3] * m[7] - m[4] * m[6]) * d,
        (m[1] * m[6] - m[0] * m[7]) * d,
        (m[0] * m[4] - m[1] * m[3]) * d,
    ])
}

/// The colour of `img` at a point in its pixels, smoothly between pixels (edges held).
fn sample(img: &RgbaImage, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (img.width() as f32, img.height() as f32);
    let x = (x - 0.5).clamp(0.0, w - 1.0);
    let y = (y - 0.5).clamp(0.0, h - 1.0);
    let (x0, y0) = (x.floor() as u32, y.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(img.width() - 1), (y0 + 1).min(img.height() - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let p = |x, y| img.get_pixel(x, y).0;
    let (a, b, c, d) = (p(x0, y0), p(x1, y0), p(x0, y1), p(x1, y1));
    let mut out = [0.0; 4];
    for (i, o) in out.iter_mut().enumerate() {
        let top = f32::from(a[i]) * (1.0 - fx) + f32::from(b[i]) * fx;
        let bottom = f32::from(c[i]) * (1.0 - fx) + f32::from(d[i]) * fx;
        *o = top * (1.0 - fy) + bottom * fy;
    }
    out
}

/// A colour a little more saturated and brighter: printed box art is punchier than the dark key art Steam keeps.
fn vivid(c: [f32; 4]) -> [f32; 4] {
    let grey = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let lift = |x: f32| ((grey + (x - grey) * 1.18) * 1.06).clamp(0.0, 255.0);
    [lift(c[0]), lift(c[1]), lift(c[2]), c[3]]
}

/// Where a point of the box (x across the front, y down, z into the picture; the front is 1 wide) lands on the
/// screen, after the box is turned and seen from the eye.
fn project(p: (f32, f32, f32), height: f32, turn: f32) -> Point2 {
    let (sin, cos) = turn.to_radians().sin_cos();
    let x = p.0 - 0.5;
    // Turned so that the right edge goes away and the left side (the spine) comes into view.
    let (xr, zr) = (x * cos - p.2 * sin, x * sin + p.2 * cos);
    let scale = EYE / (EYE + zr);
    ((xr + EYE_LEFT) * scale, (p.1 - height / 2.0) * scale)
}

/// The front and the spine of a box `h` tall (1 wide) on the screen, turned by `turn` degrees.
fn faces(h: f32, turn: f32) -> ([Point2; 4], [Point2; 4]) {
    let front3 = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (1.0, h, 0.0), (0.0, h, 0.0)];
    let spine3 = [(0.0, 0.0, DEPTH), (0.0, 0.0, 0.0), (0.0, h, 0.0), (0.0, h, DEPTH)];
    (front3.map(|p| project(p, h, turn)), spine3.map(|p| project(p, h, turn)))
}

/// The cover as a box turned by `TURNS[frame]`: a transparent picture `height` px tall, with a soft shadow.
pub fn render(cover: &RgbaImage, frame: usize, height: u32) -> RgbaImage {
    let aspect = cover.height() as f32 / cover.width().max(1) as f32;
    let h = aspect;
    let (front_s, spine_s) = faces(h, TURNS[frame.min(FRAMES - 1)]);

    // Fit the box at every turn (and room for the shadow) into the picture, the same for each frame.
    let all: Vec<Point2> = TURNS.iter().flat_map(|t| { let (f, s) = faces(h, *t); f.into_iter().chain(s) }).collect();
    let (min_x, max_x) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)));
    let (min_y, max_y) = all.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let margin = 0.06 * (max_y - min_y);
    let scale = height as f32 / (max_y - min_y + 2.0 * margin);
    let width = ((max_x - min_x + 2.0 * margin) * scale).ceil() as u32;
    let to_px = |p: Point2| ((p.0 - min_x + margin) * scale, (p.1 - min_y + margin) * scale);
    let (Some(front), Some(spine)) = (Homography::square_to(front_s.map(to_px)), Homography::square_to(spine_s.map(to_px))) else {
        return cover.clone();
    };

    let (cw, ch) = (cover.width() as f32, cover.height() as f32);
    let strip = cw * 0.14;
    let mut out = RgbaImage::new(width, height);
    let n = SAMPLES as f32;
    for py in 0..height {
        for px in 0..width {
            let mut acc = [0.0f32; 4];
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let p = (px as f32 + (sx as f32 + 0.5) / n, py as f32 + (sy as f32 + 0.5) / n);
                    let (u, v) = front.back(p);
                    let colour = if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                        let c = vivid(sample(cover, u * cw, v * ch));
                        // Light from the upper left: barely darker toward the far edge, a soft sheen across.
                        let shade = 1.0 - 0.06 * u - 0.02 * v;
                        let band = (u * 0.9 + v * 0.35) - 0.42;
                        let sheen = 26.0 * (-band * band / 0.012).exp();
                        // The near edge of the box catches the light.
                        let edge = if u < 0.012 { 1.25 } else { 1.0 };
                        Some([(c[0] * shade * edge + sheen).min(255.0), (c[1] * shade * edge + sheen).min(255.0), (c[2] * shade * edge + sheen).min(255.0), c[3]])
                    } else {
                        let (u, v) = spine.back(p);
                        if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
                            // The spine shows the cover's left edge, squeezed and in shadow.
                            let c = vivid(sample(cover, u * strip, v * ch));
                            let shade = 0.58 + 0.12 * u;
                            Some([c[0] * shade, c[1] * shade, c[2] * shade, 255.0])
                        } else {
                            None
                        }
                    };
                    if let Some(c) = colour {
                        // Premultiplied, so edges blend with what is behind.
                        let a = c[3] / 255.0;
                        acc[0] += c[0] * a;
                        acc[1] += c[1] * a;
                        acc[2] += c[2] * a;
                        acc[3] += c[3];
                    }
                }
            }
            let count = n * n;
            let alpha = acc[3] / count;
            if alpha > 0.0 {
                let k = 255.0 / acc[3];
                out.put_pixel(px, py, Rgba([(acc[0] * k).round() as u8, (acc[1] * k).round() as u8, (acc[2] * k).round() as u8, alpha.round() as u8]));
            }
        }
    }
    with_shadow(&out)
}

/// The box over a soft shadow cast down and to the right.
fn with_shadow(boxed: &RgbaImage) -> RgbaImage {
    let (w, h) = boxed.dimensions();
    let mut shadow = RgbaImage::new(w, h);
    let (dx, dy) = ((w as f32 * 0.03) as i64, (h as f32 * 0.025) as i64);
    for (x, y, p) in boxed.enumerate_pixels() {
        let (sx, sy) = (x as i64 + dx, y as i64 + dy);
        if sx >= 0 && sy >= 0 && (sx as u32) < w && (sy as u32) < h {
            shadow.put_pixel(sx as u32, sy as u32, Rgba([0, 0, 0, (f32::from(p.0[3]) * 0.55) as u8]));
        }
    }
    let mut out = imageops::blur(&shadow, h as f32 * 0.018);
    imageops::overlay(&mut out, boxed, 0, 0);
    out
}

/// The cache folder for box pictures.
fn cache_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("io.github.wolfskii.vials").join("boxes")
}

/// What is made of a cover: frame `n` of its box, or the flat cover at the size it is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Picture {
    Box(usize),
    Flat,
}

/// The file a picture of `cover` `height` px tall is kept in: named after the cover's path, when it changed, the
/// look, the picture and the size.
pub fn cache_path(cover: &Path, picture: Picture, height: u32) -> PathBuf {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    cover.hash(&mut hasher);
    std::fs::metadata(cover).and_then(|m| m.modified()).ok().hash(&mut hasher);
    LOOK.hash(&mut hasher);
    picture.hash(&mut hasher);
    height.hash(&mut hasher);
    cache_dir().join(format!("{:016x}.png", hasher.finish()))
}

/// A picture of `cover`, `height` px tall, made now if it is not in the cache yet (a fraction of a second: call off
/// the UI thread). `None` if the cover cannot be read.
pub fn cached(cover: &Path, picture: Picture, height: u32) -> Option<PathBuf> {
    let path = cache_path(cover, picture, height);
    if path.is_file() {
        return Some(path);
    }
    let img = image::open(cover).ok()?.to_rgba8();
    let height = height.clamp(16, 2048);
    let made = match picture {
        // Made smaller with a good filter here, so the vial draws it at about its own size.
        Picture::Flat => imageops::resize(&img, (img.width() * height / img.height().max(1)).max(1), height, imageops::FilterType::Lanczos3),
        Picture::Box(frame) => {
            // Big covers are made smaller first: twice the box's height is plenty to sample from.
            let img = if img.height() > height * 2 { imageops::resize(&img, (img.width() * height * 2 / img.height()).max(1), height * 2, imageops::FilterType::Triangle) } else { img };
            render(&img, frame, height)
        }
    };
    std::fs::create_dir_all(cache_dir()).ok()?;
    // Two vials may show the same game: each writes its own file, and the last rename wins.
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let tmp = path.with_extension(format!("{}.tmp", NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    made.save_with_format(&tmp, image::ImageFormat::Png).ok()?;
    std::fs::rename(&tmp, &path).ok()?;
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_sends_the_square_onto_the_quad_and_back() {
        let quad = [(10.0, 5.0), (90.0, 20.0), (85.0, 140.0), (12.0, 150.0)];
        let h = Homography::square_to(quad).unwrap();
        for (corner, q) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().zip(quad) {
            let p = h.forward(corner);
            assert!((p.0 - q.0).abs() < 1e-3 && (p.1 - q.1).abs() < 1e-3, "{corner:?} -> {p:?}, wanted {q:?}");
            let back = h.back(q);
            assert!((back.0 - corner.0).abs() < 1e-4 && (back.1 - corner.1).abs() < 1e-4);
        }
    }

    #[test]
    fn the_box_shows_the_cover_turned_with_a_darker_spine_on_its_left() {
        // A plain red cover, 2:3.
        let cover = RgbaImage::from_pixel(60, 90, Rgba([200, 40, 40, 255]));
        let boxed = render(&cover, 0, HEIGHT);
        assert_eq!(boxed.height(), HEIGHT);
        assert!(boxed.width() < HEIGHT, "taller than wide, like the cover: {}", boxed.width());
        assert_eq!(boxed.get_pixel(0, 0).0[3], 0, "the corners stay see-through");
        let row = HEIGHT / 2;
        let opaque: Vec<u32> = (0..boxed.width()).filter(|x| boxed.get_pixel(*x, row).0[3] == 255).collect();
        let (left, right) = (opaque[0], *opaque.last().unwrap());
        let spine = boxed.get_pixel(left + 2, row).0;
        let front = boxed.get_pixel((left + right) / 2, row).0;
        assert!(spine[0] < front[0], "the spine is darker: {spine:?} vs {front:?}");
        // Seen in perspective: the near (left) edge of the front is taller than the far (right) edge.
        let column_height = |x: u32| (0..HEIGHT).filter(|y| boxed.get_pixel(x, *y).0[3] > 200).count();
        assert!(column_height(left + (right - left) / 4) > column_height(right - 2), "the far side is smaller");
    }

    #[test]
    fn every_frame_of_the_turn_has_the_same_size_and_the_last_shows_less_spine() {
        let cover = RgbaImage::from_pixel(60, 90, Rgba([200, 40, 40, 255]));
        let frames: Vec<RgbaImage> = (0..FRAMES).map(|f| render(&cover, f, HEIGHT)).collect();
        assert!(frames.iter().all(|f| f.dimensions() == frames[0].dimensions()), "the frames line up");
        // Spine pixels: opaque and darker than the front's red.
        let spine = |img: &RgbaImage| img.pixels().filter(|p| p.0[3] == 255 && p.0[0] < 140).count();
        assert!(spine(&frames[FRAMES - 1]) * 2 < spine(&frames[0]), "turned toward the viewer, little spine shows");
    }
}

#[cfg(test)]
mod preview {
    /// Renders real Steam covers onto a dark sheet, to look at: `BOXART_PREVIEW=<png path> cargo test -- --ignored`.
    #[test]
    #[ignore = "reads the real Steam covers of this PC and writes a picture"]
    fn a_sheet_of_real_boxes() {
        let Some(out) = std::env::var_os("BOXART_PREVIEW") else { return };
        let root = vials_core::steam::root().expect("Steam");
        let covers: Vec<_> = [570u32, 892_970, 105_600, 3_241_660, 945_360, 1_808_500].iter().filter_map(|id| vials_core::steam::cover(root, *id)).take(2).collect();
        let boxes: Vec<_> = covers.iter().flat_map(|c| { let img = image::open(c).unwrap().to_rgba8(); (0..super::FRAMES).map(move |f| super::render(&img, f, super::HEIGHT)) }).collect();
        let (w, h) = (boxes.iter().map(|b| b.width() + 20).sum::<u32>() + 20, super::HEIGHT + 40);
        let mut sheet = image::RgbaImage::from_pixel(w, h, image::Rgba([28, 30, 36, 255]));
        let mut x = 20;
        for b in &boxes {
            image::imageops::overlay(&mut sheet, b, x as i64, 20);
            x += b.width() + 20;
        }
        sheet.save(out).unwrap();
    }
}
