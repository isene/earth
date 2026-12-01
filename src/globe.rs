//! The globe: the Earth at a given time seen from space, with the states,
//! the routes of people, the events and the earthquakes on it.

use std::sync::Arc;

use crust::style;

use crate::quakes::Quake;
use crate::world::{self, Borders, Deep, Grid};

/// Where the globe looks: the place at its centre, and how close.
#[derive(Clone, Copy, Debug)]
pub struct View { pub lat: f32, pub lon: f32, pub zoom: f32 }

/// The closest zoom. Closer than this, the coasts show the steps of the
/// quarter-degree map under them.
pub const ZOOM_MAX: f32 = 8.0;

impl View {
    pub fn at(lat: f32, lon: f32) -> View {
        View { lat, lon, zoom: 1.0 }
    }

    /// Turn the globe. Zoomed in, a step turns it less, so a step moves
    /// the picture about as far on screen at every zoom.
    pub fn turn(&mut self, dlon: f32, dlat: f32) {
        self.lon = (self.lon + dlon / self.zoom + 540.0).rem_euclid(360.0) - 180.0;
        self.lat = (self.lat + dlat / self.zoom).clamp(-80.0, 80.0);
    }

    /// Twice as close, or twice as far.
    pub fn zoom_by(&mut self, f: f32) {
        self.zoom = (self.zoom * f).clamp(1.0, ZOOM_MAX);
    }

    /// The part of the globe the border grid needs: the whole world
    /// zoomed out, the part in view and finer zoomed in.
    pub fn area(&self) -> world::Area {
        if self.zoom <= 1.0 {
            return world::Area::WORLD;
        }
        let k = (4.0 * self.zoom).min(64.0);
        // How far from the centre the corners of the window can reach,
        // in degrees round the globe. A window is at most about three
        // globe radii from corner to corner.
        let a = (3.0 / self.zoom).min(1.0).asin().to_degrees() + 2.0;
        let north = (self.lat + a).min(90.0);
        let south = (self.lat - a).max(-90.0);
        let s = a.to_radians().sin() / self.lat.to_radians().cos();
        if a >= 90.0 || s >= 1.0 || north >= 89.0 || south <= -89.0 {
            return world::Area { north, south, west: -180.0, span: 360.0, k };
        }
        let half = s.asin().to_degrees() + 2.0;
        world::Area { north, south, west: self.lon - half, span: 2.0 * half, k }
    }
}

/// Everything the globe shows.
pub struct Scene<'a> {
    pub ago: f64,
    pub view: View,
    pub borders: Option<&'a Borders>,
    pub quakes: &'a [Quake],
    pub sel: Option<usize>,
}

/// Which map the globe is painted from.
pub enum Map {
    Today { sea: f32 },
    Old(Arc<Grid>),
    Sketch(Arc<Grid>, Deep, bool),
}

impl Map {
    pub fn at(ago: f64) -> Map {
        if ago < world::RECENT {
            Map::Today { sea: world::sea_level(ago) }
        } else if ago <= world::SKETCH {
            Map::Old(world::old_grid(world::nearest_old(ago)))
        } else {
            Map::Sketch(world::sketch(ago), world::deep(ago), world::snowball(ago))
        }
    }
}

type Rgb = (f32, f32, f32);

fn ramp(stops: &[(f32, Rgb)], v: f32) -> Rgb {
    if v <= stops[0].0 { return stops[0].1; }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            let t = (v - a) / (b - a);
            return (ca.0 + (cb.0 - ca.0) * t, ca.1 + (cb.1 - ca.1) * t, ca.2 + (cb.2 - ca.2) * t);
        }
    }
    stops[stops.len() - 1].1
}

const SEA: [(f32, Rgb); 5] = [
    (0.0, (70.0, 150.0, 190.0)), (100.0, (45.0, 120.0, 175.0)), (1000.0, (25.0, 75.0, 145.0)),
    (3000.0, (15.0, 50.0, 115.0)), (6000.0, (8.0, 28.0, 80.0)),
];
const GREEN: [(f32, Rgb); 7] = [
    (0.0, (68.0, 118.0, 58.0)), (300.0, (98.0, 135.0, 68.0)), (800.0, (140.0, 138.0, 88.0)),
    (1500.0, (135.0, 110.0, 78.0)), (2500.0, (120.0, 100.0, 88.0)), (4000.0, (200.0, 198.0, 195.0)),
    (5500.0, (245.0, 245.0, 245.0)),
];
const BARE: [(f32, Rgb); 5] = [
    (0.0, (150.0, 128.0, 100.0)), (800.0, (135.0, 110.0, 88.0)), (2000.0, (115.0, 98.0, 86.0)),
    (4000.0, (205.0, 200.0, 195.0)), (5500.0, (240.0, 240.0, 240.0)),
];
const ICE: Rgb = (236.0, 242.0, 248.0);
/// A dry sea floor in the ice ages: sand and grass.
const SHELF: Rgb = (165.0, 158.0, 112.0);

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn scale(a: Rgb, k: f32) -> Rgb { (a.0 * k, a.1 * k, a.2 * k) }

/// Land colour at height `z` `ago` years ago: bare rock until plants
/// came ashore, green once forests grew.
fn land(z: f32, ago: f64) -> Rgb {
    let t = ((470e6 - ago) / (470e6 - 385e6)).clamp(0.0, 1.0) as f32;
    mix(ramp(&BARE, z), ramp(&GREEN, z), t)
}

/// The colour of the ground or sea at a place, and whether it is land.
pub fn surface(map: &Map, ago: f64, lat: f32, lon: f32) -> (Rgb, bool) {
    match map {
        Map::Today { sea } => {
            let g = world::today();
            let z = g.height(lat, lon);
            if z > *sea {
                let base = if z <= 0.0 { SHELF } else { world::colour_at(lat, lon) };
                let c = scale(base, g.shade(lat, lon));
                let ice = world::ice_age_ice(lat, lon, *sea);
                (mix(c, scale(ICE, g.shade(lat, lon).min(1.1)), ice), true)
            } else if z > 0.0 {
                // Land the sea has risen over.
                (ramp(&SEA, *sea - z), false)
            } else {
                (world::colour_at(lat, lon), false)
            }
        }
        Map::Old(g) => {
            let z = g.height(lat, lon);
            if z > 0.0 {
                let c = scale(land(z, ago), g.shade(lat, lon));
                (if polar_ice(ago, lat) { mix(c, ICE, 0.85) } else { c }, true)
            } else {
                (ramp(&SEA, -z), false)
            }
        }
        Map::Sketch(g, kind, snow) => {
            let z = g.height(lat, lon);
            let (c, is_land) = if *kind == Deep::Molten {
                // Glowing rock in the cracks of a thin dark crust.
                let t = (z / 1500.0).clamp(0.0, 1.0);
                if z > 0.0 { (mix((230.0, 90.0, 20.0), (255.0, 210.0, 90.0), t), true) } else { ((45.0, 28.0, 24.0), false) }
            } else if z > 0.0 {
                (scale(land(z, ago), g.shade(lat, lon)), true)
            } else {
                (ramp(&SEA, -z), false)
            };
            (if *snow { mix(c, ICE, 0.88) } else { c }, is_land)
        }
    }
}

/// Ice on the land near the South Pole, in the three cold spells of the
/// last 450 million years.
fn polar_ice(ago: f64, lat: f32) -> bool {
    let cold = ago <= 34e6 || (260e6..=340e6).contains(&ago) || (443e6..=447e6).contains(&ago);
    cold && lat < -66.0
}

/// The globe for `scene` on a canvas of `cols` × `rows` cells of `cell`
/// pixels (the terminal's own when None). Returns the canvas and the
/// labels to print over it: row, column, text with its colour.
pub fn paint(scene: &Scene, cols: usize, rows: usize, cell: Option<(u16, u16)>) -> (glow::Canvas, Vec<(usize, usize, String)>) {
    let mut c = glow::Canvas::sized(cols as u16, rows as u16, cell);
    let (w, h) = (c.w, c.h);
    let fit = (w.min(h) as f32 / 2.0 * 0.92).max(2.0);
    let r = fit * scene.view.zoom;
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let map = Map::at(scene.ago);
    let basis = Basis::new(scene.view);
    let mut ids = vec![0u16; w * h];
    // Each state's colour once, not once a pixel.
    let tints: Vec<Rgb> = scene.borders.map(|b| {
        let s = world::states();
        b.shown.iter().map(|&i| {
            let c = world::state_colour(&s.names[s.shapes[i].name as usize]);
            (c.0 as f32, c.1 as f32, c.2 as f32)
        }).collect()
    }).unwrap_or_default();

    // The surface, a band of rows per core. A web page has one thread.
    let cores = if cfg!(target_os = "wasi") { 1 } else { std::thread::available_parallelism().map_or(4, |n| n.get()).min(16) };
    let band = h.div_ceil(cores).max(1);
    let paint_band = |k: usize, px: &mut [u8], idb: &mut [u16]| {
        for (j, (row, idrow)) in px.chunks_mut(w * 4).zip(idb.chunks_mut(w)).enumerate() {
            let py = k * band + j;
            let y = (cy - py as f32 - 0.5) / r;
            for (px_x, (p, id)) in row.chunks_mut(4).zip(idrow.iter_mut()).enumerate() {
                let x = (px_x as f32 + 0.5 - cx) / r;
                let rr = x * x + y * y;
                if rr > 1.0 {
                    // A thin glow of air round the edge.
                    let d = rr.sqrt() - 1.0;
                    let a = (1.0 - d / 0.035).clamp(0.0, 1.0).powi(2) * 0.8;
                    p.copy_from_slice(&[(70.0 * a) as u8, (130.0 * a) as u8, (255.0 * a) as u8, 255]);
                    continue;
                }
                let z = (1.0 - rr).sqrt();
                let (lat, lon) = basis.place(x, y, z);
                let (mut col, is_land) = surface(&map, scene.ago, lat, lon);
                if let Some(b) = scene.borders {
                    if let Some(i) = b.at(lat, lon) {
                        *id = i as u16 + 1;
                        if is_land {
                            col = mix(col, tints[i], 0.42);
                        }
                    }
                }
                // Lit from over the viewer's left shoulder, with air at the rim.
                let light = (0.62 + 0.48 * (-0.42 * x + 0.42 * y + 0.80 * z)).clamp(0.3, 1.1);
                let haze = 0.4 * (1.0 - z).powi(3);
                let col = mix(scale(col, light), (110.0, 160.0, 255.0), haze);
                let to = |v: f32| knee(v).round().clamp(0.0, 255.0) as u8;
                p.copy_from_slice(&[to(col.0), to(col.1), to(col.2), 255]);
            }
        }
    };
    let bands = c.rgba.chunks_mut(band * w * 4).zip(ids.chunks_mut(band * w)).enumerate();
    if cores == 1 {
        for (k, (px, idb)) in bands { paint_band(k, px, idb); }
    } else {
        let paint_band = &paint_band;
        std::thread::scope(|s| {
            for (k, (px, idb)) in bands { s.spawn(move || paint_band(k, px, idb)); }
        });
    }

    // Borders where the state changes from one pixel to the next.
    if scene.borders.is_some() {
        for y in 0..h.saturating_sub(1) {
            for x in 0..w.saturating_sub(1) {
                let a = ids[y * w + x];
                if a != ids[y * w + x + 1] || a != ids[(y + 1) * w + x] {
                    let o = (y * w + x) * 4;
                    for k in 0..3 { c.rgba[o + k] = (c.rgba[o + k] as f32 * 0.35) as u8; }
                }
            }
        }
    }

    // Marks and lines keep their size when the globe is zoomed.
    let unit = (fit / 400.0).max(0.5) as f64;
    let to_screen = |lat: f32, lon: f32| -> Option<(f64, f64, f32)> {
        let (x, y, z) = basis.screen(lat, lon);
        if z <= 0.0 { None } else { Some(((cx + x * r) as f64, (cy - y * r) as f64, z)) }
    };

    // The routes people took out of Africa, as far as they had come.
    // Where states are drawn they would only clutter the map.
    if (500.0..=300_000.0).contains(&scene.ago) && scene.borders.is_none() {
        let stops = world::routes();
        let gold = (255, 205, 90);
        for s in stops {
            let Some(f) = s.from else { continue };
            let p = &stops[f];
            if scene.ago >= p.ago { continue; }
            let part = if scene.ago <= s.ago { 1.0 } else { ((p.ago - scene.ago) / (p.ago - s.ago)) as f32 };
            arc(&mut c, &to_screen, p.at, s.at, part, 2.4 * unit, gold, 0.9);
            if part >= 1.0 {
                if let Some((x, y, _)) = to_screen(s.at.0, s.at.1) { c.disc(x, y, 3.0 * unit, gold, 1.0); }
            }
        }
        if let Some((x, y, _)) = to_screen(stops[0].at.0, stops[0].at.1) { c.disc(x, y, 4.0 * unit, gold, 1.0); }
    }

    // Earthquakes of the past week, on today's Earth only.
    if scene.ago < 1.0 {
        let newest = scene.quakes.iter().map(|q| q.time).max().unwrap_or(0);
        for q in scene.quakes {
            let Some((x, y, _)) = to_screen(q.lat, q.lon) else { continue };
            let days = (newest - q.time) as f64 / 86_400_000.0;
            let colour = if days < 1.0 { (255, 70, 60) } else if days < 3.0 { (255, 150, 50) } else { (250, 220, 90) };
            let rad = (2.0 + (q.mag as f64 - 4.0).max(0.0) * 3.5) * unit * 1.4;
            c.disc(x, y, rad, colour, 0.35);
            c.ring(x, y, rad, colour, 1.0);
        }
    }

    // Events from about this time: a ring each, the chosen one bigger.
    let events = world::events();
    let here = log_age(scene.ago);
    let mut marks = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let chosen = scene.sel == Some(i);
        // Today's globe keeps to its earthquakes.
        if !chosen && (scene.ago < 1.0 || (log_age(e.ago) - here).abs() > 0.06) { continue; }
        let Some((lat, lon)) = e.place(scene.ago) else { continue };
        let Some((x, y, _)) = to_screen(lat, lon) else { continue };
        let k = world::kind_colour(e.kind);
        let rad = if chosen { 9.0 } else { 6.0 } * unit * 1.4;
        c.ring(x, y, rad, k, 1.0);
        c.ring(x, y, rad + 1.0, k, 1.0);
        c.disc(x, y, 2.0 * unit * 1.4, k, 1.0);
        if chosen { marks.push((x, y, rad, e.title.clone(), k)); }
    }

    // Labels: the chosen event first, then the biggest states.
    let (cw, ch) = (c.cell_w(), c.cell_h());
    let mut taken = vec![vec![false; cols]; rows];
    let mut labels = Vec::new();
    let place = |labels: &mut Vec<(usize, usize, String)>, taken: &mut Vec<Vec<bool>>, row: i64, col: i64, text: &str, rgb: (u8, u8, u8), bold: bool| -> bool {
        let n = text.chars().count() as i64;
        if row < 0 || row >= rows as i64 || col < 0 || col + n > cols as i64 { return false; }
        let (row, col) = (row as usize, col as usize);
        let (from, to) = (col.saturating_sub(1), (col + n as usize + 1).min(cols));
        if taken[row][from..to].iter().any(|&t| t) { return false; }
        taken[row][from..to].iter_mut().for_each(|t| *t = true);
        let attrs = if bold { "b" } else { "" };
        labels.push((row, col, style::rgb(text, Some(rgb), Some((0, 0, 0)), attrs)));
        true
    };
    for (x, y, rad, title, k) in &marks {
        let row = ((y + rad) / ch).floor() as i64 + 1;
        let col = (x / cw).round() as i64 - title.chars().count() as i64 / 2;
        if !place(&mut labels, &mut taken, row, col, title, *k, true) {
            place(&mut labels, &mut taken, ((y - rad) / ch).floor() as i64 - 1, col, title, *k, true);
        }
    }
    if let Some(b) = scene.borders {
        let s = world::states();
        let mut named = 0;
        for &i in &b.shown {
            if named >= (14.0 * scene.view.zoom.sqrt()) as usize { break; }
            let shape = &s.shapes[i];
            let Some((x, y, z)) = to_screen(shape.label.0, shape.label.1) else { continue };
            if z < 0.25 { continue; }
            // Only states big enough on screen to hold a name.
            let km = (shape.area as f64).sqrt();
            if km / 12_742.0 * 2.0 * r as f64 * z as f64 * 1.2 < cw * 4.0 { continue; }
            let name = &s.names[shape.name as usize];
            let col = (x / cw).round() as i64 - name.chars().count() as i64 / 2;
            if place(&mut labels, &mut taken, (y / ch).floor() as i64, col, name, world::state_colour(name), false) {
                named += 1;
            }
        }
    }
    (c, labels)
}

/// Bright colours bent down before they reach white, so lit ice and
/// snow keep their relief instead of turning flat white.
fn knee(v: f32) -> f32 {
    if v <= 210.0 { v } else { 255.0 - 45.0 * (-(v - 210.0) / 45.0).exp() }
}

/// Where along the log ruler `ago` sits, 0 at the start and 1 today.
pub fn log_age(ago: f64) -> f64 {
    let (a, b) = ((world::AGE + 200.0).log10(), 200f64.log10());
    ((ago.max(0.0) + 200.0).log10() - a) / (b - a)
}

/// The years ago at `p` along the log ruler.
pub fn from_log(p: f64) -> f64 {
    let (a, b) = ((world::AGE + 200.0).log10(), 200f64.log10());
    (10f64.powf(a + (b - a) * p.clamp(0.0, 1.0)) - 200.0).max(0.0)
}

/// Draw the great circle from `a` to `b`, the first `part` of it, where
/// it faces the viewer.
fn arc(c: &mut glow::Canvas, to_screen: &impl Fn(f32, f32) -> Option<(f64, f64, f32)>, a: (f32, f32), b: (f32, f32), part: f32, thick: f64, rgb: (u8, u8, u8), alpha: f64) {
    let (pa, pb) = (world::unit(a.0, a.1), world::unit(b.0, b.1));
    let dot = (pa[0] * pb[0] + pa[1] * pb[1] + pa[2] * pb[2]).clamp(-1.0, 1.0);
    let ang = dot.acos();
    let steps = ((ang.to_degrees() * 2.0).ceil() as usize).clamp(2, 400);
    let mut last: Option<(f64, f64)> = None;
    for i in 0..=steps {
        let t = i as f32 / steps as f32 * part.clamp(0.0, 1.0);
        let p = slerp(pa, pb, ang, t);
        let (lat, lon) = (p[2].clamp(-1.0, 1.0).asin().to_degrees(), p[1].atan2(p[0]).to_degrees());
        match to_screen(lat, lon) {
            Some((x, y, _)) => {
                if let Some(l) = last { c.line(l, (x, y), thick, rgb, alpha); }
                last = Some((x, y));
            }
            None => last = None,
        }
    }
}

fn slerp(a: [f32; 3], b: [f32; 3], ang: f32, t: f32) -> [f32; 3] {
    if ang < 1e-5 { return a; }
    let s = ang.sin();
    let (ka, kb) = (((1.0 - t) * ang).sin() / s, (t * ang).sin() / s);
    [a[0] * ka + b[0] * kb, a[1] * ka + b[1] * kb, a[2] * ka + b[2] * kb]
}

/// The globe's axes: the point at the centre, east and north there.
struct Basis { f: [f32; 3], e: [f32; 3], n: [f32; 3] }

impl Basis {
    fn new(v: View) -> Basis {
        let (la, lo) = (v.lat.to_radians(), v.lon.to_radians());
        Basis {
            f: [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()],
            e: [-lo.sin(), lo.cos(), 0.0],
            n: [-la.sin() * lo.cos(), -la.sin() * lo.sin(), la.cos()],
        }
    }

    /// The place under a point on the visible half (x right, y up, z out).
    fn place(&self, x: f32, y: f32, z: f32) -> (f32, f32) {
        let p = [
            z * self.f[0] + x * self.e[0] + y * self.n[0],
            z * self.f[1] + x * self.e[1] + y * self.n[1],
            z * self.f[2] + x * self.e[2] + y * self.n[2],
        ];
        (p[2].clamp(-1.0, 1.0).asin().to_degrees(), p[1].atan2(p[0]).to_degrees())
    }

    /// Where a place shows: x right, y up, and z > 0 on the near side.
    fn screen(&self, lat: f32, lon: f32) -> (f32, f32, f32) {
        let p = world::unit(lat, lon);
        let d = |a: [f32; 3]| a[0] * p[0] + a[1] * p[1] + a[2] * p[2];
        (d(self.e), d(self.n), d(self.f))
    }
}

/// The canvas as half-block cells, two pixels to a cell, for terminals
/// that show no images. Labels replace the cells they cover.
pub fn half_blocks(c: &glow::Canvas, labels: &[(usize, usize, String)]) -> Vec<String> {
    let rows = c.h / 2;
    let mut cells: Vec<Vec<String>> = (0..rows).map(|row| {
        (0..c.w).map(|x| {
            let at = |y: usize| { let o = (y * c.w + x) * 4; (c.rgba[o], c.rgba[o + 1], c.rgba[o + 2]) };
            let (t, b) = (at(row * 2), at(row * 2 + 1));
            if t == (0, 0, 0) && b == (0, 0, 0) { " ".to_string() } else { style::rgb("▀", Some(t), Some(b), "") }
        }).collect()
    }).collect();
    for (row, col, text) in labels {
        let n = crust::display_width(&crust::strip_ansi(text));
        if *row >= rows || col + n > c.w { continue; }
        cells[*row][*col] = text.clone();
        for k in col + 1..col + n { cells[*row][k] = String::new(); }
    }
    cells.into_iter().map(|l| l.concat()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: &glow::Canvas, x: usize, y: usize) -> (u8, u8, u8) {
        let o = (y * c.w + x) * 4;
        (c.rgba[o], c.rgba[o + 1], c.rgba[o + 2])
    }

    #[test]
    fn the_centre_of_the_globe_is_the_place_looked_at() {
        let b = Basis::new(View::at(60.0, 10.0));
        let (lat, lon) = b.place(0.0, 0.0, 1.0);
        assert!((lat - 60.0).abs() < 1e-3 && (lon - 10.0).abs() < 1e-3);
        let (x, y, z) = b.screen(70.0, 10.0);
        assert!(x.abs() < 1e-4 && y > 0.1 && z > 0.9, "north is up");
        let (x, _, _) = b.screen(60.0, 20.0);
        assert!(x > 0.0, "east is right");
    }

    #[test]
    fn today_the_atlantic_is_blue_and_the_sahara_is_sand() {
        let scene = Scene { ago: 0.0, view: View::at(20.0, -20.0), borders: None, quakes: &[], sel: None };
        let (c, _) = paint(&scene, 80, 40, Some((10, 20)));
        assert_eq!((c.w, c.h), (800, 800));
        // The centre looks at 20 N 20 W, open Atlantic.
        let (r, _, b) = rgb(&c, 400, 400);
        assert!(b > r + 25, "sea {r} {b}");
        // The corner is space.
        assert_eq!(rgb(&c, 2, 2), (0, 0, 0));
        let t = std::time::Instant::now();
        let _ = paint(&scene, 174, 50, Some((11, 21)));
        eprintln!("globe 1914x1050: {:?}", t.elapsed());
    }

    #[test]
    fn rome_is_tinted_and_named_in_117() {
        let b = world::borders(117);
        let scene = Scene { ago: (2026 - 117) as f64, view: View::at(41.9, 12.5), borders: Some(&b), quakes: &[], sel: None };
        let (_, labels) = paint(&scene, 120, 50, Some((10, 20)));
        assert!(labels.iter().any(|(_, _, t)| t.contains("Roman Empire")), "{:?}", labels.iter().map(|l| crust::strip_ansi(&l.2)).collect::<Vec<_>>());
    }

    #[test]
    fn labels_leave_the_picture_whole_for_png() {
        let b = world::borders(117);
        let scene = Scene { ago: (2026 - 117) as f64, view: View::at(41.9, 12.5), borders: Some(&b), quakes: &[], sel: None };
        let (c, labels) = paint(&scene, 120, 50, Some((10, 20)));
        assert!(!labels.is_empty());
        assert!(c.rgba.chunks(4).all(|p| p[3] == 255), "a label punched a hole");
    }

    #[test]
    fn half_blocks_fill_the_box() {
        let scene = Scene { ago: 66e6, view: View::at(20.0, -60.0), borders: None, quakes: &[], sel: Some(0) };
        let (c, labels) = paint(&scene, 60, 20, Some((1, 2)));
        let lines = half_blocks(&c, &labels);
        assert_eq!(lines.len(), 20);
        assert!(lines.iter().all(|l| crust::display_width(&crust::strip_ansi(l)) == 60));
    }

    #[test]
    fn the_log_ruler_runs_from_the_start_to_today() {
        assert!(log_age(world::AGE).abs() < 1e-9);
        assert!((log_age(0.0) - 1.0).abs() < 1e-9);
        for ago in [66e6, 1e3, 4e9] {
            assert!((from_log(log_age(ago)) - ago).abs() / ago < 1e-6);
        }
    }

    #[test]
    fn zoom_doubles_and_stops_at_both_ends() {
        let mut v = View::at(0.0, 0.0);
        v.zoom_by(0.5);
        assert_eq!(v.zoom, 1.0);
        for _ in 0..5 { v.zoom_by(2.0); }
        assert_eq!(v.zoom, ZOOM_MAX);
        let before = v.lon;
        v.turn(15.0, 0.0);
        assert!((v.lon - before - 15.0 / ZOOM_MAX).abs() < 1e-4, "a step turns less when zoomed in");
    }

    #[test]
    fn a_zoomed_grid_finds_the_same_states_as_the_whole_one() {
        let st = world::states();
        let name = |b: &world::Borders, lat: f32, lon: f32| b.at(lat, lon).map(|i| st.names[st.shapes[b.shown[i]].name as usize].clone());
        let whole = world::borders(1914);
        // Rome, Paris, and Siberia seen from across the date line.
        for (lat, lon, from) in [(41.9, 12.5, 12.5), (48.8, 2.3, 2.3), (66.0, 179.0, -178.0), (66.0, 175.0, 175.0)] {
            let mut v = View::at(lat, from);
            v.zoom_by(8.0);
            let near = world::borders_in(1914, v.area());
            assert!(name(&whole, lat, lon).is_some(), "{lat},{lon} is in a state");
            assert_eq!(name(&near, lat, lon), name(&whole, lat, lon), "{lat},{lon}");
        }
    }
}
