//! What the Earth looked like at a given time: the map, the ages of rock,
//! the events, the routes people took and the states of history.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Today's heights at a quarter degree, from NOAA's ETOPO 2022 (public
/// domain). One signed byte per point, see `height`; zlib, each row kept
/// as its difference from the row above.
const TODAY: &[u8] = include_bytes!("../data/today.z");
/// Today's colours, NASA's Blue Marble (public domain), 2048 × 1024.
const TODAY_JPG: &[u8] = include_bytes!("../data/today.jpg");
/// 109 maps of the old Earth, one per 5 million years back to 540 million
/// years ago, 1 degree a point: Scotese and Wright (2018), PALEOMAP
/// PaleoDEMs, CC BY 4.0. Each packed like `TODAY`, listed in `PALEO_TXT`.
const PALEO: &[u8] = include_bytes!("../data/paleo.z");
const PALEO_TXT: &str = include_str!("../data/paleo.txt");
/// The borders of states since 3400 BC: Cliopatria (Seshat), CC BY 4.0.
const EMPIRES: &[u8] = include_bytes!("../data/empires.z");
const EVENTS: &str = include_str!("../data/events.tsv");
const ROUTES: &str = include_str!("../tools/routes.tsv");

/// How old the Earth is, in years.
pub const AGE: f64 = 4.54e9;
/// Before this, the map is today's; from it to `SKETCH` the nearest old map.
pub const RECENT: f64 = 2.5e6;
pub const SKETCH: f64 = 542.5e6;
/// The first year Cliopatria has borders for.
pub const FIRST_YEAR: i32 = -3400;

/// Metres for each of the 256 byte values of a packed map.
fn heights() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0f32; 256];
        for (b, v) in t.iter_mut().enumerate() {
            let c = b as u8 as i8 as f32;
            *v = if c >= 0.0 {
                if c <= 20.0 { c * 10.0 } else { 200.0 + (c - 20.0) * 70.0 }
            } else {
                let d = -c;
                -(if d <= 20.0 { d * 10.0 } else { 200.0 + (d - 20.0) * 90.0 })
            };
        }
        t
    })
}

fn unpack(data: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut px = miniz_oxide::inflate::decompress_to_vec_zlib(data).unwrap_or_default();
    if px.len() != w * h { px = vec![0; w * h]; }
    for i in w..px.len() { px[i] = px[i].wrapping_add(px[i - w]); }
    let t = heights();
    px.into_iter().map(|b| t[b as usize]).collect()
}

/// A height map on a grid of latitude and longitude, north row first,
/// with a light-from-the-north-west shade for each point.
pub struct Grid {
    pub w: usize,
    pub h: usize,
    /// Point-registered (rows at 90, 89, … -90) or cell-centred.
    points: bool,
    pub z: Vec<f32>,
    pub shade: Vec<f32>,
}

impl Grid {
    fn new(w: usize, h: usize, points: bool, z: Vec<f32>) -> Grid {
        let mut g = Grid { w, h, points, z, shade: Vec::new() };
        g.shade = g.hillshade();
        g
    }

    /// Grid coordinates of a place.
    fn at(&self, lat: f32, lon: f32) -> (f32, f32) {
        let (w, h) = (self.w as f32, self.h as f32);
        if self.points {
            ((lon + 180.0) / 360.0 * w, (90.0 - lat) / 180.0 * (h - 1.0))
        } else {
            ((lon + 180.0) / 360.0 * w - 0.5, (90.0 - lat) / 180.0 * h - 0.5)
        }
    }

    fn bilinear(&self, v: &[f32], lat: f32, lon: f32) -> f32 {
        let (x, y) = self.at(lat, lon);
        let y = y.clamp(0.0, (self.h - 1) as f32);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let w = self.w as i64;
        let xi = |x: f32| (x as i64).rem_euclid(w) as usize;
        let (a, b) = (xi(x0), xi(x0 + 1.0));
        let r0 = y0 as usize;
        let r1 = (r0 + 1).min(self.h - 1);
        let top = v[r0 * self.w + a] * (1.0 - fx) + v[r0 * self.w + b] * fx;
        let bot = v[r1 * self.w + a] * (1.0 - fx) + v[r1 * self.w + b] * fx;
        top * (1.0 - fy) + bot * fy
    }

    pub fn height(&self, lat: f32, lon: f32) -> f32 { self.bilinear(&self.z, lat, lon) }
    pub fn shade(&self, lat: f32, lon: f32) -> f32 { self.bilinear(&self.shade, lat, lon) }

    /// How much brighter or darker each point is, lit from the north-west:
    /// 1 on flat ground, more on slopes facing the light. Land only; the
    /// sea floor stays flat so the sea reads as one surface.
    fn hillshade(&self) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let deg = 180.0 / h as f32;
        let mut out = vec![1.0f32; w * h];
        for y in 0..h {
            let lat = (90.0 - (y as f32 + 0.5) * deg).to_radians();
            // Metres between neighbours, east-west shrinking towards the poles.
            let dy = deg * 111_000.0;
            let dx = (dy * lat.cos()).max(dy * 0.05);
            for x in 0..w {
                let z = self.z[y * w + x];
                if z <= 0.0 { continue; }
                let e = self.z[y * w + (x + 1) % w];
                let we = self.z[y * w + (x + w - 1) % w];
                let n = self.z[y.saturating_sub(1) * w + x];
                let s = self.z[(y + 1).min(h - 1) * w + x];
                let gx = (e.max(0.0) - we.max(0.0)) / (2.0 * dx);
                let gy = (n.max(0.0) - s.max(0.0)) / (2.0 * dy);
                // Light from the north-west: ground rising to the east or
                // falling to the north faces it. Coarse maps get more relief.
                let k = 14.0 * (deg / 0.25).sqrt();
                out[y * w + x] = (1.0 + k * (gx - gy) * 0.7).clamp(0.55, 1.45);
            }
        }
        out
    }
}

/// Today's Earth, unpacked on first use.
pub fn today() -> &'static Grid {
    static G: OnceLock<Grid> = OnceLock::new();
    G.get_or_init(|| Grid::new(1440, 720, false, unpack(TODAY, 1440, 720)))
}

/// Today's colours: width, height and RGB bytes.
pub fn today_colours() -> &'static (usize, usize, Vec<u8>) {
    static C: OnceLock<(usize, usize, Vec<u8>)> = OnceLock::new();
    C.get_or_init(|| {
        match image::load_from_memory_with_format(TODAY_JPG, image::ImageFormat::Jpeg) {
            Ok(img) => {
                let rgb = img.to_rgb8();
                (rgb.width() as usize, rgb.height() as usize, rgb.into_raw())
            }
            Err(_) => (1, 1, vec![40, 80, 140]),
        }
    })
}

/// Today's colour at a place, read bilinearly.
pub fn colour_at(lat: f32, lon: f32) -> (f32, f32, f32) {
    let (w, h, px) = today_colours();
    let x = (lon + 180.0) / 360.0 * *w as f32 - 0.5;
    let y = ((90.0 - lat) / 180.0 * *h as f32 - 0.5).clamp(0.0, (*h - 1) as f32);
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let xi = |x: f32| (x as i64).rem_euclid(*w as i64) as usize;
    let (a, b) = (xi(x0), xi(x0 + 1.0));
    let r0 = y0 as usize;
    let r1 = (r0 + 1).min(h - 1);
    let get = |r: usize, c: usize, k: usize| px[(r * w + c) * 3 + k] as f32;
    let mut out = [0f32; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let top = get(r0, a, k) * (1.0 - fx) + get(r0, b, k) * fx;
        let bot = get(r1, a, k) * (1.0 - fx) + get(r1, b, k) * fx;
        *o = top * (1.0 - fy) + bot * fy;
    }
    (out[0], out[1], out[2])
}

/// One of the old maps: its age in millions of years and its name.
pub struct OldMap { pub ma: f64, pub name: String, start: usize, len: usize }

pub fn old_maps() -> &'static Vec<OldMap> {
    static L: OnceLock<Vec<OldMap>> = OnceLock::new();
    L.get_or_init(|| {
        let mut at = 0;
        PALEO_TXT.lines().filter_map(|l| {
            let mut p = l.split('\t');
            let ma = p.next()?.parse().ok()?;
            let name = p.next()?.to_string();
            let len: usize = p.next()?.parse().ok()?;
            let m = OldMap { ma, name, start: at, len };
            at += len;
            Some(m)
        }).collect()
    })
}

/// The old map nearest to `ago` years ago.
pub fn nearest_old(ago: f64) -> usize {
    let ma = ago / 1e6;
    let maps = old_maps();
    (0..maps.len()).min_by(|&a, &b| (maps[a].ma - ma).abs().total_cmp(&(maps[b].ma - ma).abs())).unwrap_or(0)
}

/// Unpack old map `i`. The last few are kept, so stepping back and forth
/// does not unpack them again.
pub fn old_grid(i: usize) -> std::sync::Arc<Grid> {
    use std::sync::{Arc, Mutex};
    static CACHE: OnceLock<Mutex<Vec<(usize, Arc<Grid>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut c = cache.lock().unwrap();
    if let Some((_, g)) = c.iter().find(|(k, _)| *k == i) { return g.clone(); }
    let m = &old_maps()[i];
    let g = Arc::new(Grid::new(360, 181, true, unpack(&PALEO[m.start..m.start + m.len], 360, 181)));
    if c.len() >= 6 { c.remove(0); }
    c.push((i, g.clone()));
    g
}

// ── Before the old maps: a sketch ──────────────────────────────────────

/// What the Earth was like before 540 million years ago, for the sketch.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Deep { Molten, Water, Islands, Land, Super }

pub fn deep(ago: f64) -> Deep {
    match ago {
        a if a > 4.4e9 => Deep::Molten,
        a if a > 4.0e9 => Deep::Water,
        a if a > 2.5e9 => Deep::Islands,
        a if (1.3e9..=1.8e9).contains(&a) || (0.75e9..=1.1e9).contains(&a) => Deep::Super,
        _ => Deep::Land,
    }
}

/// True while the ice reached the equator.
pub fn snowball(ago: f64) -> bool {
    (2.1e9..=2.4e9).contains(&ago) || (0.66e9..=0.72e9).contains(&ago) || (0.635e9..=0.65e9).contains(&ago)
}

/// A made-up height map for a time before the old maps, the same each
/// time for the same stretch of time. Nobody knows where the land was.
pub fn sketch(ago: f64) -> std::sync::Arc<Grid> {
    use std::sync::{Arc, Mutex};
    // One sketch per 100 million years, so land does not jump on every key.
    let slot = (ago / 1e8).floor() as u64;
    static CACHE: OnceLock<Mutex<Vec<(u64, Arc<Grid>)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Vec::new()));
    let mut c = cache.lock().unwrap();
    if let Some((_, g)) = c.iter().find(|(k, _)| *k == slot) { return g.clone(); }
    let kind = deep(ago);
    let land = match kind { Deep::Molten => 0.45, Deep::Water => 0.02, Deep::Islands => 0.06, Deep::Land => 0.22, Deep::Super => 0.26 };
    let (w, h) = (360usize, 181usize);
    let seed = slot.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x5DEE_CE66;
    // Where a supercontinent gathers.
    let hub = {
        let a = (hash3(seed, 1, 2, 3) * 2.0 - 1.0) * 50.0;
        let b = (hash3(seed, 4, 5, 6) * 2.0 - 1.0) * 180.0;
        unit(a, b)
    };
    let mut v = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let p = unit(90.0 - y as f32, x as f32 - 180.0);
            let mut n = fbm(seed, p[0] * 2.2, p[1] * 2.2, p[2] * 2.2);
            if kind == Deep::Super {
                let d = p[0] * hub[0] + p[1] * hub[1] + p[2] * hub[2];
                n += (d - 0.4).max(-0.3) * 0.9;
            }
            v[y * w + x] = n;
        }
    }
    let mut sorted = v.clone();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let cut = sorted[((sorted.len() as f32 * land) as usize).min(sorted.len() - 1)];
    let top = sorted[0] - cut;
    let bottom = cut - sorted[sorted.len() - 1];
    let z: Vec<f32> = v.into_iter().map(|n| {
        if n >= cut { 50.0 + (n - cut) / top.max(1e-6) * 2500.0 } else { -200.0 - (cut - n) / bottom.max(1e-6) * 4500.0 }
    }).collect();
    let g = Arc::new(Grid::new(w, h, true, z));
    if c.len() >= 6 { c.remove(0); }
    c.push((slot, g.clone()));
    g
}

pub fn unit(lat: f32, lon: f32) -> [f32; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin()]
}

fn hash3(seed: u64, x: i64, y: i64, z: i64) -> f32 {
    let mut h = seed ^ (x as u64).wrapping_mul(0x8CB9_2BA7_2F3D_8DD7);
    h ^= (y as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(17);
    h ^= (z as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F).rotate_left(31);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

fn noise(seed: u64, x: f32, y: f32, z: f32) -> f32 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (fx, fy, fz) = (s(x - xi), s(y - yi), s(z - zi));
    let (xi, yi, zi) = (xi as i64, yi as i64, zi as i64);
    let c = |dx, dy, dz| hash3(seed, xi + dx, yi + dy, zi + dz);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), fx);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), fx);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), fx);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), fx);
    lerp(lerp(x00, x10, fy), lerp(x01, x11, fy), fz)
}

fn fbm(seed: u64, x: f32, y: f32, z: f32) -> f32 {
    let (mut sum, mut amp, mut f) = (0.0, 1.0, 1.0);
    for o in 0..5 {
        sum += amp * noise(seed.wrapping_add(o), x * f, y * f, z * f);
        amp *= 0.5;
        f *= 2.03;
    }
    sum
}

// ── Sea level and ice in the ice ages ──────────────────────────────────

/// Sea level against today's, in metres, over the last ice age and the
/// one before. Rough, after Spratt and Lisiecki (2016).
pub fn sea_level(ago: f64) -> f32 {
    const CURVE: [(f64, f32); 21] = [
        (0.0, 0.0), (6_500.0, -2.0), (8_000.0, -15.0), (10_000.0, -40.0), (11_700.0, -55.0),
        (13_000.0, -70.0), (14_500.0, -90.0), (16_000.0, -105.0), (19_000.0, -125.0), (26_000.0, -125.0),
        (30_000.0, -90.0), (40_000.0, -80.0), (50_000.0, -80.0), (60_000.0, -85.0), (70_000.0, -70.0),
        (80_000.0, -30.0), (100_000.0, -30.0), (115_000.0, -25.0), (125_000.0, 6.0), (130_000.0, -5.0),
        (140_000.0, -120.0),
    ];
    if ago >= 140_000.0 { return 0.0; }
    let i = CURVE.iter().position(|&(t, _)| t > ago).unwrap_or(CURVE.len() - 1).max(1);
    let ((t0, s0), (t1, s1)) = (CURVE[i - 1], CURVE[i]);
    s0 + (s1 - s0) * ((ago - t0) / (t1 - t0)) as f32
}

/// How far south the ice sheets reached at `lon` at the peak of the last
/// ice age, and how many degrees of longitude it is to the sheet's end;
/// None where no sheet was. A rough line after Ehlers and Gibbard.
fn ice_line(lon: f32) -> Option<(f32, f32)> {
    const NA: [(f32, f32); 6] = [(-140.0, 60.0), (-125.0, 47.0), (-110.0, 49.0), (-90.0, 39.5), (-75.0, 41.0), (-52.0, 47.0)];
    const EU: [(f32, f32); 8] = [(-11.0, 51.5), (-5.0, 51.0), (0.0, 52.5), (10.0, 53.5), (20.0, 52.5), (30.0, 54.5), (45.0, 59.0), (65.0, 63.0)];
    for line in [&NA[..], &EU[..]] {
        let (first, last) = (line[0].0, line[line.len() - 1].0);
        if lon < first || lon > last { continue; }
        let i = line.iter().position(|&(x, _)| x >= lon).unwrap_or(1).max(1);
        let ((x0, y0), (x1, y1)) = (line[i - 1], line[i]);
        return Some((y0 + (y1 - y0) * (lon - x0) / (x1 - x0).max(1e-6), (lon - first).min(last - lon)));
    }
    None
}

/// How much ice covers a place on today's map at sea level `sea`: 0 none,
/// 1 full. The ice sheets grow with the fall of the sea, and their edge
/// wanders a little and bends north at the ends.
pub fn ice_age_ice(lat: f32, lon: f32, sea: f32) -> f32 {
    let f = (-sea / 125.0).clamp(0.0, 1.0);
    if f < 0.3 || lat < 38.0 { return 0.0; }
    let Some((full, end)) = ice_line(lon) else { return 0.0 };
    let bend = (1.0 - end / 14.0).max(0.0).powi(2) * 18.0;
    let p = unit(lat, lon);
    let wobble = (fbm(7, p[0] * 9.0, p[1] * 9.0, p[2] * 9.0) - 0.97) * 3.5;
    let edge = full + bend + wobble + (1.0 - f) / 0.7 * (63.0 - full);
    ((lat - edge) / 1.5).clamp(0.0, 1.0)
}

// ── Ages of rock ───────────────────────────────────────────────────────

/// A stretch of geological time, in millions of years ago, with its
/// colour from the International Chronostratigraphic Chart.
pub struct Span { pub from: f64, pub to: f64, pub level: u8, pub name: &'static str, pub rgb: (u8, u8, u8), pub text: &'static str }

macro_rules! span {
    ($f:expr, $t:expr, $l:expr, $n:expr, $c:expr, $x:expr) => {
        Span { from: $f, to: $t, level: $l, name: $n, rgb: ((($c as u32) >> 16) as u8, (($c as u32) >> 8) as u8, ($c as u32) as u8), text: $x }
    };
}

pub const SPANS: &[Span] = &[
    span!(4540.0, 4031.0, 0, "Hadean", 0xAE027E, "The Earth is new and hot. Rocks from space crash down, and the first oceans form."),
    span!(4031.0, 2500.0, 0, "Archean", 0xF0047F, "Single cells live in the sea. There is no oxygen in the air."),
    span!(2500.0, 538.8, 0, "Proterozoic", 0xF73563, "Oxygen builds up in the air. Cells grow a nucleus, then join into the first bodies."),
    span!(538.8, 0.0, 0, "Phanerozoic", 0x9AD9DD, "Animals with shells and bones. Life spreads onto land."),
    span!(4031.0, 3600.0, 1, "Eoarchean", 0xDA037F, ""),
    span!(3600.0, 3200.0, 1, "Paleoarchean", 0xF444A9, ""),
    span!(3200.0, 2800.0, 1, "Mesoarchean", 0xF768A9, ""),
    span!(2800.0, 2500.0, 1, "Neoarchean", 0xF99BC1, ""),
    span!(2500.0, 1600.0, 1, "Paleoproterozoic", 0xF74370, ""),
    span!(1600.0, 1000.0, 1, "Mesoproterozoic", 0xFDB462, ""),
    span!(1000.0, 538.8, 1, "Neoproterozoic", 0xFEB342, ""),
    span!(538.8, 251.902, 1, "Paleozoic", 0x99C08D, ""),
    span!(251.902, 66.0, 1, "Mesozoic", 0x67C5CA, ""),
    span!(66.0, 0.0, 1, "Cenozoic", 0xF2F91D, ""),
    span!(1000.0, 720.0, 2, "Tonian", 0xFEBF4E, "Rodinia, the supercontinent, breaks apart."),
    span!(720.0, 635.0, 2, "Cryogenian", 0xFECC5C, "Snowball Earth: ice covers the planet twice."),
    span!(635.0, 538.8, 2, "Ediacaran", 0xFED96A, "The first large animals, soft as jellyfish, live on the sea floor."),
    span!(538.8, 485.4, 2, "Cambrian", 0x7FA056, "Trilobites and the first animals with eyes and shells fill the seas. The land is bare."),
    span!(485.4, 443.8, 2, "Ordovician", 0x009270, "Corals, nautiloids and the first fish. The first plants creep onto land."),
    span!(443.8, 419.2, 2, "Silurian", 0xB3E1B6, "Coral reefs spread. Small plants and the first animals live on land."),
    span!(419.2, 358.9, 2, "Devonian", 0xCB8C37, "The age of fishes. The first forests grow, and animals with four legs crawl ashore."),
    span!(358.9, 298.9, 2, "Carboniferous", 0x67A599, "Swamp forests that become coal. Dragonflies as big as crows, and the first reptiles."),
    span!(298.9, 251.902, 2, "Permian", 0xF04028, "Pangaea is one huge dry land. Reptiles and the ancestors of mammals rule it."),
    span!(251.902, 201.4, 2, "Triassic", 0x812B92, "Life recovers from the Great Dying. The first dinosaurs and the first mammals."),
    span!(201.4, 145.0, 2, "Jurassic", 0x34B2C9, "Giant dinosaurs and the first birds. Pangaea splits apart."),
    span!(145.0, 66.0, 2, "Cretaceous", 0x7FC64E, "Flowers and bees appear. Tyrannosaurus and Triceratops. It ends with an asteroid."),
    span!(66.0, 23.03, 2, "Paleogene", 0xFD9A52, "Mammals grow large after the dinosaurs. Whales go back to the sea."),
    span!(23.03, 2.58, 2, "Neogene", 0xFFE619, "Grasslands spread. Apes, then the first of the human line."),
    span!(2.58, 0.0, 2, "Quaternary", 0xF9F97F, "Ice ages come and go. Humans spread over the whole Earth."),
    span!(66.0, 56.0, 3, "Paleocene", 0xFDA75F, ""),
    span!(56.0, 33.9, 3, "Eocene", 0xFDB46C, ""),
    span!(33.9, 23.03, 3, "Oligocene", 0xFEC07A, ""),
    span!(23.03, 5.333, 3, "Miocene", 0xFFFF00, ""),
    span!(5.333, 2.58, 3, "Pliocene", 0xFFFF99, ""),
    span!(2.58, 0.0117, 3, "Pleistocene", 0xFFF2AE, "Mammoths and ice ages. Homo sapiens appears and spreads out of Africa."),
    span!(0.0117, 0.0, 3, "Holocene", 0xFEF2E0, "The ice has melted. Farming, towns, writing and all of history."),
];

/// The spans that hold `ago` years ago, the widest first.
pub fn spans_at(ago: f64) -> Vec<&'static Span> {
    let ma = ago / 1e6;
    // On a boundary the older span wins: the asteroid 66 million years
    // ago ends the Cretaceous. The very start belongs to the Hadean.
    let mut v: Vec<&Span> = SPANS.iter().filter(|s| (ma < s.from || s.from >= 4540.0) && ma >= s.to).collect();
    v.sort_by_key(|s| s.level);
    v
}

// ── Events ─────────────────────────────────────────────────────────────

pub struct Event {
    pub ago: f64,
    pub kind: u8,
    /// Where it happened, on today's map.
    pub at: Option<(f32, f32)>,
    /// Where that place was on the old map of its time.
    pub then: Option<(f32, f32)>,
    pub title: String,
    pub text: String,
}

impl Event {
    /// Where to show it on the map for `ago`: the old place on an old map,
    /// today's place on today's map, nowhere on a sketch.
    pub fn place(&self, ago: f64) -> Option<(f32, f32)> {
        if ago > SKETCH { None } else if ago >= RECENT { self.then } else { self.at }
    }
}

pub fn events() -> &'static Vec<Event> {
    static L: OnceLock<Vec<Event>> = OnceLock::new();
    L.get_or_init(|| {
        EVENTS.lines().filter_map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            if p.len() < 8 { return None; }
            let pair = |a: &str, b: &str| Some((a.parse().ok()?, b.parse().ok()?));
            Some(Event {
                ago: p[0].parse().ok()?,
                kind: p[1].bytes().next()?,
                at: pair(p[2], p[3]),
                then: pair(p[4], p[5]),
                title: p[6].to_string(),
                text: p[7].to_string(),
            })
        }).collect()
    })
}

pub fn kind_name(k: u8) -> &'static str {
    match k {
        b'i' => "impact", b'x' => "extinction", b'l' => "life", b'h' => "humans",
        b't' => "history", b'c' => "climate", _ => "the Earth",
    }
}

pub fn kind_colour(k: u8) -> (u8, u8, u8) {
    match k {
        b'i' => (255, 140, 40),
        b'x' => (235, 60, 90),
        b'l' => (110, 220, 110),
        b'h' => (255, 215, 80),
        b't' => (200, 150, 255),
        b'c' => (120, 210, 255),
        _ => (215, 180, 140),
    }
}

// ── Routes ─────────────────────────────────────────────────────────────

/// A place people reached, the place they came from, and when.
pub struct Stop { pub from: Option<usize>, pub at: (f32, f32), pub ago: f64, pub name: String }

pub fn routes() -> &'static Vec<Stop> {
    static L: OnceLock<Vec<Stop>> = OnceLock::new();
    L.get_or_init(|| {
        let rows: Vec<Vec<&str>> = ROUTES.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).map(|l| l.split('\t').collect()).collect();
        let ids: HashMap<&str, usize> = rows.iter().enumerate().map(|(i, r)| (r[0], i)).collect();
        rows.iter().filter_map(|r| {
            Some(Stop {
                from: ids.get(r[1]).copied(),
                at: (r[2].parse().ok()?, r[3].parse().ok()?),
                ago: r[4].parse().ok()?,
                name: r[5].to_string(),
            })
        }).collect()
    })
}

// ── States of history ──────────────────────────────────────────────────

/// One shape of one state over a stretch of years, rings in degrees.
pub struct State {
    pub name: u16,
    pub from: i16,
    pub to: i16,
    pub area: u32,
    pub label: (f32, f32),
    pub rings: Vec<Vec<(f32, f32)>>,
}

pub struct States { pub names: Vec<String>, pub shapes: Vec<State> }

pub fn states() -> &'static States {
    static S: OnceLock<States> = OnceLock::new();
    S.get_or_init(|| {
        let raw = miniz_oxide::inflate::decompress_to_vec_zlib(EMPIRES).unwrap_or_default();
        let mut r = Reader { b: &raw, i: 0 };
        let n = r.u32() as usize;
        let names = String::from_utf8_lossy(r.take(n)).split('\n').map(String::from).collect();
        let count = r.u32() as usize;
        let mut shapes = Vec::with_capacity(count);
        for _ in 0..count {
            if r.i + 16 > r.b.len() { break; }
            let name = r.u16();
            let from = r.i16();
            let to = r.i16();
            let area = r.u32();
            let lat = r.i16() as f32 / 60.0;
            let lon = r.i16() as f32 / 60.0;
            let nr = r.u16() as usize;
            let mut rings = Vec::with_capacity(nr);
            for _ in 0..nr {
                let np = r.u16() as usize;
                let (mut x, mut y) = (0i32, 0i32);
                let mut ring = Vec::with_capacity(np);
                for _ in 0..np {
                    x += r.i16() as i32;
                    y += r.i16() as i32;
                    ring.push((x as f32 / 60.0, y as f32 / 60.0));
                }
                rings.push(ring);
            }
            shapes.push(State { name, from, to, area, label: (lat, lon), rings });
        }
        States { names, shapes }
    })
}

struct Reader<'a> { b: &'a [u8], i: usize }

impl Reader<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let end = (self.i + n).min(self.b.len());
        let s = &self.b[self.i..end];
        self.i = end;
        s
    }
    fn u16(&mut self) -> u16 { let s = self.take(2); if s.len() == 2 { u16::from_le_bytes([s[0], s[1]]) } else { 0 } }
    fn i16(&mut self) -> i16 { self.u16() as i16 }
    fn u32(&mut self) -> u32 { let s = self.take(4); if s.len() == 4 { u32::from_le_bytes([s[0], s[1], s[2], s[3]]) } else { 0 } }
}

/// The part of the globe a border grid covers, and its fineness in
/// cells per degree. Zoomed out it is the whole world at a quarter
/// degree; zoomed in it is the part in view, finer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area { pub north: f32, pub south: f32, pub west: f32, pub span: f32, pub k: f32 }

impl Area {
    pub const WORLD: Area = Area { north: 90.0, south: -90.0, west: -180.0, span: 360.0, k: 4.0 };

    fn rows(&self) -> usize { ((self.north - self.south) * self.k).round().max(1.0) as usize }
    fn cols(&self) -> usize { (self.span * self.k).round().max(1.0) as usize }
}

/// The states on the map in `year`, as a grid over `area` that holds
/// 1 + the index into the returned list of shapes (0 for none).
pub struct Borders { pub year: i32, pub area: Area, pub ids: Vec<u16>, pub shown: Vec<usize> }

#[cfg(test)]
pub fn borders(year: i32) -> Borders {
    borders_in(year, Area::WORLD)
}

pub fn borders_in(year: i32, area: Area) -> Borders {
    let st = states();
    let y = year.clamp(FIRST_YEAR, 2024) as i16;
    let mut shown: Vec<usize> = (0..st.shapes.len()).filter(|&i| st.shapes[i].from <= y && y <= st.shapes[i].to).collect();
    // Big ones first, so a small state inside a big one stays on top.
    shown.sort_by(|&a, &b| st.shapes[b].area.cmp(&st.shapes[a].area));
    let (rows, cols, k) = (area.rows(), area.cols(), area.k);
    let whole = area.span >= 360.0;
    let mut ids = vec![0u16; rows * cols];
    // Where each row's middle line crosses the outline, row by row.
    let mut cross: Vec<Vec<f32>> = vec![Vec::new(); rows];
    for (n, &i) in shown.iter().enumerate() {
        let s = &st.shapes[i];
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        let (mut south, mut north) = (90f32, -90f32);
        for r in &s.rings {
            for &(x, y) in r {
                lo = lo.min(x); hi = hi.max(x);
                south = south.min(y); north = north.max(y);
            }
        }
        if north < area.south || south > area.north { continue; }
        if !whole {
            // Outside the strip of longitude, shifted either way round.
            let hit = [-360.0, 0.0, 360.0].iter().any(|o| hi + o >= area.west && lo + o <= area.west + area.span);
            if !hit { continue; }
        }
        let r0 = (((area.north - north) * k - 0.5).floor().max(0.0)) as usize;
        let r1 = (((area.north - south) * k - 0.5).ceil().max(0.0) as usize).min(rows - 1);
        if r0 > r1 { continue; }
        for row in &mut cross[r0..=r1] { row.clear(); }
        for r in &s.rings {
            let m = r.len();
            for j in 0..m {
                let (x0, y0) = r[j];
                let (x1, y1) = r[(j + 1) % m];
                if y0 == y1 { continue; }
                // Only the rows whose middle line this edge crosses.
                let (top, bot) = (y0.max(y1), y0.min(y1));
                let a = (((area.north - top) * k - 0.5).ceil().max(r0 as f32)) as usize;
                let b = (((area.north - bot) * k - 0.5).floor().min(r1 as f32)).max(-1.0) as i64;
                for row in a as i64..=b {
                    let lat = area.north - (row as f32 + 0.5) / k;
                    if (y0 > lat) != (y1 > lat) {
                        cross[row as usize].push(x0 + (lat - y0) / (y1 - y0) * (x1 - x0));
                    }
                }
            }
        }
        for row in r0..=r1 {
            let xs = &mut cross[row];
            xs.sort_by(f32::total_cmp);
            for pair in xs.chunks(2) {
                if pair.len() < 2 { break; }
                let c0 = ((pair[0] - area.west) * k - 0.5).ceil() as i64;
                let c1 = ((pair[1] - area.west) * k - 0.5).floor() as i64;
                if whole {
                    for c in c0..=c1 {
                        ids[row * cols + c.rem_euclid(cols as i64) as usize] = n as u16 + 1;
                    }
                } else {
                    let turn = (360.0 * k).round() as i64;
                    for o in [-turn, 0, turn] {
                        for c in (c0 + o).max(0)..=(c1 + o).min(cols as i64 - 1) {
                            ids[row * cols + c as usize] = n as u16 + 1;
                        }
                    }
                }
            }
        }
    }
    Borders { year, area, ids, shown }
}

impl Borders {
    /// The state at a place: an index into `shown`, if any.
    pub fn at(&self, lat: f32, lon: f32) -> Option<usize> {
        let a = &self.area;
        let (rows, cols) = (a.rows(), a.cols());
        let row = (((a.north - lat) * a.k).max(0.0) as usize).min(rows - 1);
        let col = if a.span >= 360.0 {
            (((lon - a.west) * a.k) as i64).rem_euclid(cols as i64) as usize
        } else {
            let c = ((lon - a.west).rem_euclid(360.0) * a.k) as usize;
            if c >= cols { return None; }
            c
        };
        let v = self.ids[row * cols + col];
        if v == 0 { None } else { Some(v as usize - 1) }
    }
}

/// A colour of its own for each state, the same in every year.
pub fn state_colour(name: &str) -> (u8, u8, u8) {
    let mut h: u32 = 0x811C_9DC5;
    for b in name.bytes() { h = (h ^ b as u32).wrapping_mul(0x0100_0193); }
    let hue = (h % 360) as f32;
    let sat = 0.55 + ((h >> 9) % 30) as f32 / 100.0;
    hsv(hue, sat, 0.95)
}

pub fn hsv(h: f32, s: f32, v: f32) -> (u8, u8, u8) {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x),
        3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x),
    };
    let to = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    (to(r), to(g), to(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn today_has_mountains_and_deep_sea_where_they_are() {
        let g = today();
        // A quarter-degree grid misses the peak, so look round it.
        let top = (0..16).flat_map(|i| (0..16).map(move |j| (27.5 + i as f32 * 0.0625, 86.5 + j as f32 * 0.0625)))
            .map(|(la, lo)| g.height(la, lo)).fold(f32::MIN, f32::max);
        assert!(top > 5000.0, "the Himalaya: {top}");
        assert!(g.height(11.35, 142.2) < -8000.0, "the Mariana Trench");
        assert!(g.height(59.9, 10.7) > 0.0, "Oslo is land");
        assert!(g.height(57.0, 3.0) < 0.0, "the North Sea is sea");
        let (r, gr, b) = colour_at(23.0, 13.0);
        assert!(r > b + 40.0 && gr > b, "the Sahara is sandy: {r} {gr} {b}");
    }

    #[test]
    fn the_old_maps_cover_540_million_years() {
        let maps = old_maps();
        assert_eq!(maps.len(), 109);
        assert_eq!(maps[0].ma, 0.0);
        assert_eq!(maps[maps.len() - 1].ma, 540.0);
        assert_eq!(maps[nearest_old(66e6)].ma, 65.0);
        // In the Late Permian there is one big land, Pangaea, around the equator.
        let g = old_grid(nearest_old(255e6));
        let land = g.z.iter().filter(|&&z| z > 0.0).count() as f32 / g.z.len() as f32;
        assert!((0.2..0.5).contains(&land), "land {land}");
    }

    #[test]
    fn the_sea_fell_in_the_ice_age_and_rose_after() {
        assert_eq!(sea_level(0.0), 0.0);
        assert!(sea_level(20_000.0) < -120.0);
        assert!(sea_level(9_000.0) > -40.0 && sea_level(9_000.0) < -15.0);
        assert_eq!(sea_level(500_000.0), 0.0);
        // At the peak the ice covers Oslo and Chicago, but not Rome.
        let s = sea_level(20_000.0);
        assert!(ice_age_ice(59.9, 10.7, s) > 0.9);
        assert!(ice_age_ice(41.9, -87.6, s) > 0.5);
        assert_eq!(ice_age_ice(41.9, 12.5, s), 0.0);
        assert_eq!(ice_age_ice(59.9, 10.7, 0.0), 0.0);
        // Beringia is dry land at the peak.
        assert!(today().height(65.5, -168.0) > s);
    }

    #[test]
    fn spans_name_the_time() {
        let names = |ago: f64| spans_at(ago).iter().map(|s| s.name).collect::<Vec<_>>();
        assert_eq!(names(66.5e6), vec!["Phanerozoic", "Mesozoic", "Cretaceous"]);
        assert_eq!(names(66e6), vec!["Phanerozoic", "Mesozoic", "Cretaceous"], "the asteroid ends the Cretaceous");
        assert_eq!(names(AGE), vec!["Hadean"]);
        assert_eq!(names(1e3), vec!["Phanerozoic", "Cenozoic", "Quaternary", "Holocene"]);
        assert_eq!(names(0.0), vec!["Phanerozoic", "Cenozoic", "Quaternary", "Holocene"]);
        assert_eq!(names(4.2e9), vec!["Hadean"]);
        assert_eq!(names(3.0e9), vec!["Archean", "Mesoarchean"]);
    }

    #[test]
    fn events_and_routes_read() {
        let ev = events();
        assert!(ev.len() > 100);
        assert!(ev.windows(2).all(|w| w[0].ago >= w[1].ago), "oldest first");
        let chix = ev.iter().find(|e| e.title == "Chicxulub").unwrap();
        assert!(chix.then.is_some() && chix.at.is_some());
        let r = routes();
        assert!(r.len() > 40 && r[0].from.is_none());
        assert!(r.iter().skip(1).all(|s| s.from.is_some()));
        assert!(r.iter().all(|s| s.from.map_or(true, |f| r[f].ago >= s.ago)), "people arrive after they leave");
    }

    #[test]
    fn rome_holds_rome_in_117_and_the_mongols_hold_karakorum_in_1279() {
        let st = states();
        assert!(st.shapes.len() > 10_000);
        let b = borders(117);
        let at_rome = b.at(41.9, 12.5).map(|k| st.names[st.shapes[b.shown[k]].name as usize].as_str());
        assert_eq!(at_rome, Some("Roman Empire"));
        let b = borders(1279);
        let at = b.at(47.2, 102.8).map(|k| st.names[st.shapes[b.shown[k]].name as usize].clone()).unwrap_or_default();
        assert!(at.contains("Mongol") || at.contains("Yuan"), "{at}");
        assert_eq!(state_colour("Roman Empire"), state_colour("Roman Empire"));
    }

    #[test]
    fn a_sketch_has_the_land_it_should() {
        let g = sketch(1.0e9);
        let land = g.z.iter().filter(|&&z| z > 0.0).count() as f32 / g.z.len() as f32;
        assert!((0.2..0.32).contains(&land), "land {land}");
        assert_eq!(deep(4.5e9), Deep::Molten);
        assert!(snowball(700e6) && !snowball(600e6));
    }
}
