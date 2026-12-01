//! earth — the Earth through 4.5 billion years.
//!
//! A globe in real pixels through glow where the terminal shows images,
//! else in half-block cells. ← → move through time on a log scale, from
//! the molten Earth to today; ↑ ↓ jump from event to event (impacts,
//! extinctions, life, people, empires) and turn the globe to it. Today's
//! globe shows the week's earthquakes. Nothing runs between key presses.

mod globe;
mod quakes;
mod world;

use std::sync::mpsc;

use crust::{style, Crust, Input, Pane};
#[cfg(not(target_os = "wasi"))]
use crust::Wake;

/// A web page runs one thread, so nothing there wakes the key wait.
#[cfg(target_os = "wasi")]
struct Wake;
#[cfg(target_os = "wasi")]
impl Wake {
    fn new() -> Option<Wake> { None }
    fn drain(&mut self) {}
    fn waker(&self) -> Wake { Wake }
    fn wake(&self) {}
}

use globe::{Scene, View};
use quakes::Quake;

/// The year the data counts back from: "66 million years ago" means
/// before 2026.
const NOW: i64 = 2026;
/// Calendar years are shown back to 10,000 BC.
const CALENDAR: f64 = 12_026.0;
/// Background of the bars and the timeline.
const BAR: (u8, u8, u8) = (28, 28, 34);

struct State {
    ago: f64,
    view: View,
    /// The event picked with ↑ ↓ or found with /.
    sel: Option<usize>,
    quakes: Vec<Quake>,
    states_on: bool,
    borders: Option<world::Borders>,
}

impl State {
    /// The calendar year, where there are states to show. Today's globe
    /// is the Earth from space, with its earthquakes and no borders.
    fn year(&self) -> Option<i32> {
        (self.ago >= 1.0 && self.ago <= (NOW - world::FIRST_YEAR as i64) as f64).then(|| (NOW - self.ago.round() as i64) as i32)
    }

    /// Fill the borders for the year on screen, if that year has changed.
    fn settle(&mut self) {
        match if self.states_on { self.year() } else { None } {
            None => self.borders = None,
            Some(y) => {
                let area = self.view.area();
                if self.borders.as_ref().map(|b| (b.year, b.area)) != Some((y, area)) {
                    self.borders = Some(world::borders_in(y, area));
                }
            }
        }
    }

    /// Move to `ago`, picking the event that happened then, if one did.
    fn go(&mut self, ago: f64) {
        self.ago = ago.clamp(0.0, world::AGE);
        self.sel = world::events().iter().position(|e| e.ago == self.ago);
    }

    /// Move to event `i` and turn the globe to where it happened.
    fn jump(&mut self, i: usize) {
        let e = &world::events()[i];
        self.ago = e.ago;
        self.sel = Some(i);
        if let Some((lat, lon)) = e.place(e.ago) {
            self.view = View { lat: lat.clamp(-60.0, 60.0), lon, zoom: self.view.zoom };
        }
    }
}

type Fetch = mpsc::Receiver<Result<Vec<Quake>, String>>;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("earth — the Earth through 4.5 billion years (Fe2O3 suite)");
        println!();
        println!("Usage: earth [--find TEXT]   (open on an event or a time, as / does)");
        println!("       earth --png FILE [--when 66Ma|1492|500BC] [--find TEXT] [--at LAT,LON] [--size 120x50]");
        println!();
        println!("Keys: ← →  back / forward in time     PgUp PgDn  ten times as far     Home End  the start / today");
        println!("      ↑ ↓  the event before / after   Shift+arrows  turn the globe    / find an event or a time");
        println!("      s  states on / off              r  fetch the week's earthquakes again");
        println!("      Ctrl+A  ask Claude              q  quit");
        return;
    }
    if args.iter().any(|a| a == "-v" || a == "--version") {
        println!("earth {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--png") {
        std::process::exit(png(&args, args.get(i + 1)));
    }

    let (quakes, fresh) = quakes::cached();
    let mut st = State { ago: 0.0, view: View::at(20.0, 20.0), sel: None, quakes, states_on: true, borders: None };
    let first = args.iter().position(|a| a == "--find").and_then(|i| args.get(i + 1)).and_then(|q| seek(&mut st, q));
    st.settle();
    Crust::init();
    Crust::set_app_identity("Earth");
    Crust::clear_screen();
    let mut wake = Wake::new();
    // A web page has no network, so no earthquakes there.
    let online = cfg!(not(target_os = "wasi"));
    let mut fetch: Option<Fetch> = if fresh || !online { None } else { Some(start_fetch(&wake)) };
    let mut images: Option<glow::Display> = None;
    render(&st, first.as_deref(), &mut images);
    loop {
        // Without a wake from the fetch, look for its answer each second
        // while one is on the way; otherwise wait for a key and nothing else.
        let wait = if fetch.is_some() && wake.is_none() { Some(1) } else { None };
        let key = Input::getchr(wait);
        let mut note = None;
        if let Some(rx) = &fetch {
            if let Ok(got) = rx.try_recv() {
                fetch = None;
                match got {
                    Ok(q) => st.quakes = q,
                    Err(e) => note = Some(format!("No earthquakes: {e}")),
                }
                if key.is_none() || key.as_deref() == Some("WAKE") {
                    if let Some(w) = wake.as_mut() { w.drain(); }
                    render(&st, note.as_deref(), &mut images);
                    continue;
                }
            }
        }
        let Some(key) = key else { continue };
        match key.as_str() {
            "q" | "Q" => break,
            "WAKE" => { if let Some(w) = wake.as_mut() { w.drain(); } continue; }
            "LEFT" => st.go(older(st.ago)),
            "RIGHT" => st.go(younger(st.ago)),
            "PgUP" => st.go((st.ago + 200.0) * 10.0 - 200.0),
            "PgDOWN" => st.go(((st.ago + 200.0) / 10.0 - 200.0).max(0.0)),
            "HOME" => st.go(world::AGE),
            "END" => st.go(0.0),
            "UP" => if let Some(i) = before(&st) { st.jump(i) } else { continue },
            "DOWN" => if let Some(i) = after(&st) { st.jump(i) } else { continue },
            "S-LEFT" => st.view.turn(-15.0, 0.0),
            "S-RIGHT" => st.view.turn(15.0, 0.0),
            "S-UP" => st.view.turn(0.0, 10.0),
            "S-DOWN" => st.view.turn(0.0, -10.0),
            "+" | "=" => st.view.zoom_by(2.0),
            "-" => st.view.zoom_by(0.5),
            "s" => st.states_on = !st.states_on,
            "r" if !online => note = Some("A web page has no network; earth on your own machine shows this week's earthquakes".into()),
            "r" => {
                if fetch.is_none() { fetch = Some(start_fetch(&wake)); }
                note = Some("Asking the USGS for the week's earthquakes".into());
            }
            "/" => note = search(&mut st),
            // Ctrl+A, as in every Fe2O3 app: a Claude session about what
            // the globe shows.
            "C-A" if crust::CLAUDE => {
                if let Some(d) = images.as_mut() { d.clear_all(); }
                let intro = "I am in earth, my app that shows the Earth through 4.5 billion years: \
                             drifting continents, impacts, extinctions, people and empires.";
                if !crust::claude_session("Earth", intro, &claude_context(&st)) {
                    note = Some("claude is not on the PATH".into());
                }
                Crust::clear_screen();
            }
            "RESIZE" => {}
            _ => continue,
        }
        st.settle();
        render(&st, note.as_deref(), &mut images);
    }
    // An image left placed would sit over the shell after we exit.
    if let Some(d) = images.as_mut() { d.clear_all(); }
    Crust::cleanup();
    let _ = &mut wake;
}

/// Ask the USGS on a thread of its own; the answer comes on the channel,
/// and the wake, where there is one, ends the key wait for it.
fn start_fetch(wake: &Option<Wake>) -> Fetch {
    let (tx, rx) = mpsc::channel();
    let waker = wake.as_ref().map(|w| w.waker());
    std::thread::spawn(move || {
        let _ = tx.send(quakes::fetch());
        if let Some(w) = &waker { w.wake(); }
    });
    rx
}

// ── Time ───────────────────────────────────────────────────────────────

/// A round step of about a twentieth of the time back, so one key press
/// moves as far through the Cretaceous as through the Middle Ages, by
/// the scale of each.
fn step(ago: f64) -> f64 {
    let raw = 0.05 * (ago + 200.0);
    let base = 10f64.powf(raw.log10().floor());
    let m = raw / base;
    base * if m < 1.414 { 1.0 } else if m < 3.162 { 2.0 } else if m < 7.07 { 5.0 } else { 10.0 }
}

/// The calendar year of `ago` with no year zero: 1 AD, then 1 BC as -1.
fn year_of(ago: f64) -> i64 {
    let y = NOW - ago.round() as i64;
    if y >= 1 { y } else { y - 1 }
}

fn ago_of(year: i64) -> f64 {
    (NOW - if year >= 1 { year } else { year + 1 }) as f64
}

/// One step back. In calendar time the year lands on a round number.
fn older(ago: f64) -> f64 {
    let s = step(ago);
    if ago < CALENDAR {
        let (y, s) = (year_of(ago), s as i64);
        let to = (y - 1).div_euclid(s) * s;
        return ago_of(if to == 0 { -1 } else { to });
    }
    (((ago / s).floor() + 1.0) * s).min(world::AGE)
}

/// One step forward, the same way.
fn younger(ago: f64) -> f64 {
    let s = step(ago);
    if ago <= CALENDAR {
        let (y, s) = (year_of(ago), s as i64);
        let to = (y.div_euclid(s) + 1) * s;
        return ago_of(if to == 0 { 1 } else { to }.min(NOW)).max(0.0);
    }
    (((ago / s).ceil() - 1.0) * s).max(0.0)
}

/// The event before the one picked, or the last one before now.
fn before(st: &State) -> Option<usize> {
    match st.sel {
        Some(i) => i.checked_sub(1),
        None => world::events().iter().rposition(|e| e.ago > st.ago),
    }
}

fn after(st: &State) -> Option<usize> {
    let n = world::events().len();
    match st.sel {
        Some(i) => (i + 1 < n).then_some(i + 1),
        None => world::events().iter().position(|e| e.ago < st.ago),
    }
}

/// A number with a few decimals, the zeros at the end cut.
fn trim(x: f64, decimals: usize) -> String {
    let s = format!("{x:.decimals$}");
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

/// 12345 as "12,345".
fn sep(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 { out.push(','); }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn year_name(y: i64) -> String {
    if y >= 1 { format!("{y} AD") } else { format!("{} BC", -y) }
}

/// When, in full: "66 million years ago", "1492 AD".
fn when(ago: f64) -> String {
    if ago < 0.5 { return format!("Today, {NOW}"); }
    if ago <= CALENDAR { return year_name(year_of(ago)); }
    if ago >= 1e9 { return format!("{} billion years ago", trim(ago / 1e9, 2)); }
    if ago >= 1e6 { return format!("{} million years ago", trim(ago / 1e6, if ago < 1e7 { 2 } else { 1 })); }
    format!("{} years ago", sep(ago.round() as i64))
}

/// When, short, for lists: "66 Ma", "1492 AD".
fn when_short(ago: f64) -> String {
    if ago < 0.5 { return "now".into(); }
    if ago <= CALENDAR { return year_name(year_of(ago)); }
    if ago >= 1e9 { return format!("{} Ga", trim(ago / 1e9, 2)); }
    if ago >= 1e6 { return format!("{} Ma", trim(ago / 1e6, 1)); }
    format!("{} ka", trim(ago / 1e3, 1))
}

/// A time typed in: "66 Ma", "4.5 Ga", "300 ka", "500 BC", "1492" (a
/// year), "20000" (years ago, being later than now).
fn parse_when(q: &str) -> Option<f64> {
    let s: String = q.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    let cut = s.find(|c: char| c.is_alphabetic()).unwrap_or(s.len());
    let n: f64 = s[..cut].parse().ok()?;
    let ago = match &s[cut..] {
        "ga" | "billion" | "billionyearsago" => n * 1e9,
        "ma" | "million" | "millionyearsago" => n * 1e6,
        "ka" | "thousand" | "thousandyearsago" => n * 1e3,
        "bc" | "bce" => ago_of(-(n.round() as i64)),
        "ad" | "ce" => ago_of(n.round() as i64),
        "" if n <= NOW as f64 && n >= 1.0 => ago_of(n.round() as i64),
        "" | "yearsago" | "ya" => n,
        _ => return None,
    };
    Some(ago.clamp(0.0, world::AGE))
}

// ── Find ───────────────────────────────────────────────────────────────

/// `/` asks for an event or a time and goes there. Returns what to say
/// when nothing matches.
fn search(st: &mut State) -> Option<String> {
    let (cols, rows) = Crust::terminal_size();
    let mut bar = Pane::new(1, rows, cols, 1, 255, 236);
    bar.wrap = false;
    bar.scroll = false;
    let query = bar.ask_or_cancel(" Find an event, or a time like 66 Ma or 500 BC: ", "")?;
    seek(st, &query)
}

/// Go to the time or the event a search names. A time that is an
/// event's time turns the globe to the event as well.
fn seek(st: &mut State, query: &str) -> Option<String> {
    if query.trim().is_empty() { return None; }
    if let Some(ago) = parse_when(query) {
        st.go(ago);
        if let Some(i) = st.sel { st.jump(i); }
        return None;
    }
    match find(query) {
        Some(i) => { st.jump(i); None }
        None => Some(format!("Nothing found for {}", query.trim())),
    }
}

/// The event a search means: a title that is the text, starts with it
/// or holds it, then a story that holds it. Case and accents do not
/// matter.
fn find(query: &str) -> Option<usize> {
    let q = fold(query.trim());
    if q.is_empty() { return None; }
    let ev = world::events();
    let titles: Vec<String> = ev.iter().map(|e| fold(&e.title)).collect();
    titles.iter().position(|t| *t == q)
        .or_else(|| titles.iter().position(|t| t.starts_with(&q)))
        .or_else(|| titles.iter().position(|t| t.contains(&q)))
        .or_else(|| ev.iter().position(|e| fold(&e.text).contains(&q)))
}

/// Lower case without accents, so "mjolnir" finds Mjølnir.
fn fold(s: &str) -> String {
    s.chars().flat_map(|c| c.to_lowercase()).map(|c| match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ø' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        c => c,
    }).collect()
}

// ── What the globe shows, in words ─────────────────────────────────────

/// Which map the globe is painted from, in a sentence.
fn map_note(ago: f64) -> String {
    if ago < 1.0 { return "Today's Earth, from NASA's Blue Marble and NOAA's heights.".into(); }
    if ago < world::RECENT {
        let sea = world::sea_level(ago);
        if sea < -5.0 {
            return format!("Today's map with the sea {} m lower and the ice sheets of the ice age.", (-sea).round());
        }
        return "Today's map: the land had nearly its shape of today.".into();
    }
    if ago <= world::SKETCH {
        let m = &world::old_maps()[world::nearest_old(ago)];
        return format!("The map of {} million years ago ({}), from Scotese and Wright's PALEOMAP.", trim(m.ma, 0), spaced(&m.name));
    }
    let mut s = match world::deep(ago) {
        world::Deep::Molten => "A sketch: the Earth is a ball of molten rock under a thin crust.",
        world::Deep::Water => "A sketch: the first oceans, with a few islands of crust. Nobody knows where they lay.",
        world::Deep::Islands => "A sketch: small continents in a world ocean. Nobody knows where they lay.",
        world::Deep::Super => "A sketch: the land is gathered in one supercontinent. Nobody knows its shape.",
        world::Deep::Land => "A sketch: nobody knows where the land lay this long ago.",
    }.to_string();
    if world::snowball(ago) { s.push_str(" Ice covers the Earth to the equator."); }
    s
}

/// "EarlyMiddleCarboniferous" as "Early Middle Carboniferous".
fn spaced(s: &str) -> String {
    let mut out = String::new();
    let mut prev = ' ';
    for c in s.chars() {
        if c.is_uppercase() && prev.is_lowercase() { out.push(' '); }
        out.push(c);
        prev = c;
    }
    out
}

fn level_name(level: u8) -> &'static str {
    ["eon", "era", "period", "epoch"][level.min(3) as usize]
}

/// The six events nearest in time to `ago`, oldest first.
fn nearby(ago: f64, sel: Option<usize>) -> Vec<usize> {
    let ev = world::events();
    let here = globe::log_age(ago);
    let mut idx: Vec<usize> = (0..ev.len()).collect();
    idx.sort_by(|&a, &b| {
        let d = |i: usize| (globe::log_age(ev[i].ago) - here).abs();
        d(a).total_cmp(&d(b))
    });
    idx.truncate(6);
    if let Some(s) = sel {
        if !idx.contains(&s) { idx.pop(); idx.push(s); }
    }
    idx.sort();
    idx
}

/// The states on the map, biggest first, each name once.
fn state_names(b: &world::Borders, n: usize) -> Vec<String> {
    let s = world::states();
    let mut out: Vec<String> = Vec::new();
    for &i in &b.shown {
        let name = &s.names[s.shapes[i].name as usize];
        if !out.contains(name) { out.push(name.clone()); }
        if out.len() >= n { break; }
    }
    out
}

fn claude_context(st: &State) -> String {
    let ev = world::events();
    let mut s = format!("The globe shows the Earth {}.\n{}\n", when(st.ago).to_lowercase(), map_note(st.ago));
    let spans: Vec<String> = world::spans_at(st.ago).iter().map(|x| format!("{} {}", x.name, level_name(x.level))).collect();
    s.push_str(&format!("Geological time: {}.\n", spans.join(", ")));
    s.push_str(&format!("The globe is turned to latitude {:.0}, longitude {:.0}.\n", st.view.lat, st.view.lon));
    if let Some(i) = st.sel {
        let e = &ev[i];
        s.push_str(&format!("\nThe event picked: {} ({}, {}). {}\n", e.title, world::kind_name(e.kind), when_short(e.ago), e.text));
    }
    s.push_str("\nEvents nearest this time:\n");
    for i in nearby(st.ago, st.sel) {
        let e = &ev[i];
        s.push_str(&format!("- {}: {} ({}). {}\n", when_short(e.ago), e.title, world::kind_name(e.kind), e.text));
    }
    let reached: Vec<&str> = world::routes().iter().filter(|r| r.ago >= st.ago).map(|r| r.name.as_str()).collect();
    if !reached.is_empty() && st.ago > 500.0 {
        s.push_str(&format!("\nHomo sapiens has reached: {}.\n", reached.join(", ")));
    }
    if let Some(b) = &st.borders {
        s.push_str(&format!("\nStates on the map in {}: {}.\n", year_name(year_of(st.ago)), state_names(b, 25).join(", ")));
    }
    if st.ago < 1.0 && !st.quakes.is_empty() {
        s.push_str(&format!("\nEarthquakes of magnitude 4.5 and up in the past week (USGS): {}. The biggest:\n", st.quakes.len()));
        for q in st.quakes.iter().take(5) {
            s.push_str(&format!("- M{:.1} {}\n", q.mag, q.place));
        }
    }
    s
}

// ── Drawing ────────────────────────────────────────────────────────────

/// Paint the screen, with `note` on the bottom row if there is one.
/// `images` is the image display, made on the first paint; where the
/// terminal shows images the globe is real pixels.
fn render(st: &State, note: Option<&str>, images: &mut Option<glow::Display>) {
    let d = images.get_or_insert_with(glow::Display::new);
    let (cols, rows) = Crust::terminal_size();
    let (cols, rows) = (cols as usize, rows as usize);
    let panel_w = if cols >= 90 { (cols * 36 / 100).clamp(34, 56) } else { 0 };
    let gw = cols - panel_w;
    // A row for the header, two for the timeline, one for the footer.
    let gh = rows.saturating_sub(4).max(4);
    let mut facts = vec!["Earth".to_string(), when(st.ago)];
    if let Some(s) = world::spans_at(st.ago).last() {
        facts.push(format!("{} {}", s.name, level_name(s.level)));
    }
    if st.view.zoom > 1.0 {
        facts.insert(2, format!("zoom {}×", st.view.zoom));
    }
    header(cols, facts, "←→ time   ↑↓ events   ⇧+arrows turn   / find   q quit");

    let scene = Scene { ago: st.ago, view: st.view, borders: st.borders.as_ref(), quakes: &st.quakes, sel: st.sel };
    let mut main = Pane::new(1, 2, gw as u16, gh as u16, 255, 16);
    main.wrap = false;
    main.scroll = false;
    if d.real_pixels() {
        let (mut canvas, labels) = globe::paint(&scene, gw, gh, None);
        // Holes where the labels go, so the text shows through.
        for (row, col, text) in &labels {
            canvas.hole(*row, *col, crust::display_width(&crust::strip_ansi(text)));
        }
        main.set_text(&label_text(&labels, gw, gh));
        main.refresh();
        d.swap_canvas(&canvas, 1, 2);
    } else {
        let (canvas, labels) = globe::paint(&scene, gw, gh, Some((1, 2)));
        main.set_text(&globe::half_blocks(&canvas, &labels).join("\n"));
        main.refresh();
    }
    if panel_w > 0 {
        let mut p = Pane::new(gw as u16 + 1, 2, panel_w as u16, gh as u16, 252, 16);
        p.wrap = false;
        p.scroll = false;
        p.set_text(&panel(st, panel_w - 2, gh).join("\n"));
        p.refresh();
    }
    let mut t = Pane::new(1, gh as u16 + 2, cols as u16, 2, 252, 16);
    t.wrap = false;
    t.scroll = false;
    t.set_text(&timeline(st, cols).join("\n"));
    t.refresh();
    footer(cols, rows, &match note {
        Some(n) => style::fg(n, 222),
        None => footer_text(st),
    });
}

/// Blank lines with the labels in their places, for the text under the
/// pixel globe.
fn label_text(labels: &[(usize, usize, String)], w: usize, h: usize) -> String {
    let mut rows: Vec<Vec<(usize, &String)>> = vec![Vec::new(); h];
    for (r, c, t) in labels {
        if *r < h { rows[*r].push((*c, t)); }
    }
    rows.into_iter().map(|mut v| {
        v.sort_by_key(|x| x.0);
        let mut line = String::new();
        let mut at = 0;
        for (c, t) in v {
            if c < at { continue; }
            line.push_str(&" ".repeat(c - at));
            line.push_str(t);
            at = c + crust::display_width(t);
        }
        line.push_str(&" ".repeat(w.saturating_sub(at)));
        line
    }).collect::<Vec<_>>().join("\n")
}

/// Words cut into lines of at most `width` characters.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for w in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + w.chars().count() > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() { line.push(' '); }
        line.push_str(w);
    }
    if !line.is_empty() { out.push(line); }
    out
}

/// The side panel, `w` characters wide and at most `h` lines.
fn panel(st: &State, w: usize, h: usize) -> Vec<String> {
    let ev = world::events();
    let mut out: Vec<String> = Vec::new();
    let pad = |s: String| format!(" {s}");
    out.push(pad(style::bold(&style::fg(&when(st.ago), 255))));
    if st.ago >= 0.5 && st.ago <= CALENDAR {
        out.push(pad(style::fg(&format!("{} years ago", sep(st.ago.round() as i64)), 248)));
    }
    out.push(String::new());
    let spans = world::spans_at(st.ago);
    for s in &spans {
        out.push(pad(format!("{} {} {}", style::rgb("█", Some(s.rgb), None, ""), style::fg(s.name, 255), style::fg(level_name(s.level), 244))));
    }
    if let Some(s) = spans.iter().rev().find(|s| !s.text.is_empty()) {
        for l in wrap(s.text, w) { out.push(pad(style::fg(&l, 250))); }
    }
    out.push(String::new());
    for l in wrap(&map_note(st.ago), w) { out.push(pad(style::fg(&l, 244))); }
    out.push(String::new());

    out.push(pad(style::bold(&style::fg("Events near this time", 255))));
    for i in nearby(st.ago, st.sel) {
        let e = &ev[i];
        let k = world::kind_colour(e.kind);
        let t = when_short(e.ago);
        let room = w.saturating_sub(12);
        let title: String = e.title.chars().take(room).collect();
        let mark = if st.sel == Some(i) { style::rgb("▸", Some(k), None, "b") } else { " ".into() };
        let title = if st.sel == Some(i) { style::rgb(&title, Some(k), None, "b") } else { style::rgb(&title, Some(k), None, "") };
        out.push(format!("{mark}{} {title}", style::fg(&format!("{t:>9}"), 245)));
    }
    if let Some(i) = st.sel {
        out.push(String::new());
        for l in wrap(&ev[i].text, w) { out.push(pad(style::fg(&l, 252))); }
    }

    if st.ago < 1.0 && !st.quakes.is_empty() {
        out.push(String::new());
        out.push(pad(style::bold(&style::fg("Earthquakes this week", 255))));
        let q = &st.quakes[0];
        let text = format!("{} of magnitude 4.5 or more. The biggest, M{:.1}: {}.", st.quakes.len(), q.mag, q.place);
        for l in wrap(&text, w) { out.push(pad(style::fg(&l, 250))); }
    }
    if let Some(b) = &st.borders {
        out.push(String::new());
        out.push(pad(style::bold(&style::fg(&format!("States in {}", year_name(year_of(st.ago))), 255))));
        let room = h.saturating_sub(out.len()).min(10);
        for name in state_names(b, room) {
            let c = world::state_colour(&name);
            let name: String = name.chars().take(w.saturating_sub(2)).collect();
            out.push(pad(format!("{} {}", style::rgb("■", Some(c), None, ""), style::fg(&name, 252))));
        }
    }
    out.truncate(h);
    out
}

/// Two rows: a dot for each event, in its colour, with ▼ for now; and
/// the ages of rock in their chart colours, named where a name fits.
/// The scale is logarithmic, so history gets room beside the eons.
fn timeline(st: &State, cols: usize) -> Vec<String> {
    let ev = world::events();
    let col_of = |ago: f64| ((globe::log_age(ago) * cols as f64) as usize).min(cols.saturating_sub(1));
    let mut dots: Vec<Option<(u8, u8, u8)>> = vec![None; cols];
    for e in ev { dots[col_of(e.ago)] = Some(world::kind_colour(e.kind)); }
    if let Some(i) = st.sel { dots[col_of(ev[i].ago)] = Some(world::kind_colour(ev[i].kind)); }
    let here = col_of(st.ago);
    let top: String = (0..cols).map(|c| {
        if c == here { style::rgb("▼", Some((255, 255, 255)), Some(BAR), "b") }
        else if let Some(k) = dots[c] { style::rgb("•", Some(k), Some(BAR), "") }
        else { style::rgb(" ", None, Some(BAR), "") }
    }).collect();

    let colour = |c: usize| world::spans_at(globe::from_log((c as f64 + 0.5) / cols as f64)).last().map(|s| s.rgb).unwrap_or((80, 80, 80));
    let mut cells: Vec<(char, (u8, u8, u8))> = (0..cols).map(|c| (' ', colour(c))).collect();
    let mut used = vec![false; cols];
    // The finest spans are named first. A wider span is named only where
    // none of the spans inside it got a name, so a name never sits on
    // another span's colour beside a name of its own.
    let inside = |o: &world::Span, s: &world::Span| o.level > s.level && o.from <= s.from && o.to >= s.to;
    let mut named: Vec<&world::Span> = Vec::new();
    for level in (0..=3u8).rev() {
        for s in world::SPANS.iter().filter(|s| s.level == level) {
            if named.iter().any(|o| inside(o, s)) { continue; }
            let c0 = (globe::log_age(s.from * 1e6) * cols as f64).ceil() as usize;
            let c1 = ((globe::log_age(s.to * 1e6) * cols as f64).floor() as usize).min(cols);
            let n = s.name.chars().count();
            if c1 <= c0 || n + 2 > c1 - c0 { continue; }
            let start = c0 + (c1 - c0 - n) / 2;
            if used[start.saturating_sub(1)..(start + n + 1).min(cols)].iter().any(|&u| u) { continue; }
            for (k, ch) in s.name.chars().enumerate() {
                cells[start + k].0 = ch;
                used[start + k] = true;
            }
            named.push(s);
        }
    }
    let band: String = cells.iter().map(|&(ch, bg)| {
        let light = bg.0 as u32 * 3 + bg.1 as u32 * 6 + bg.2 as u32 > 1100;
        let fg = if light { (20, 20, 20) } else { (240, 240, 240) };
        style::rgb(&ch.to_string(), Some(fg), Some(bg), "")
    }).collect();
    vec![top, band]
}

/// The keys this build can honour: a web page has no network and no Claude.
const KEYS: &str = if crust::CLAUDE {
    "PgUp PgDn ten times as far   Home End start, today   + - zoom   s states   r earthquakes   Ctrl+A Claude"
} else {
    "PgUp PgDn ten times as far   Home End start, today   + - zoom   s states"
};

fn footer_text(st: &State) -> String {
    match st.sel {
        Some(i) => {
            let e = &world::events()[i];
            format!("{}  {}", style::rgb(&e.title, Some(world::kind_colour(e.kind)), None, "b"), style::fg(&e.text, 250))
        }
        None => style::fg(KEYS, 245),
    }
}

/// The top bar: facts on the left, keys and version on the right. The
/// keys always show.
fn header(cols: usize, facts: Vec<String>, keys: &str) {
    let version = crust::version_tag("earth", env!("CARGO_PKG_VERSION"));
    let right_w = keys.chars().count() + 3 + crust::display_width(&version);
    let left = bar_left(cols, facts, right_w);
    // Too narrow for both: the keys stay, the version goes.
    let right = if left.chars().count() + right_w + 2 > cols { keys.to_string() } else { format!("{keys}   {version}") };
    let pad = cols.saturating_sub(left.chars().count() + crust::display_width(&right)).max(1);
    let mut bar = Pane::new(1, 1, cols as u16, 1, 255, 236);
    bar.wrap = false;
    bar.scroll = false;
    bar.set_text(&format!("{left}{}{right}", " ".repeat(pad)));
    bar.refresh();
}

/// The facts that fit beside `right_w` columns. A narrow window loses
/// the app's name first, then facts from the end, so the time stays.
fn bar_left(cols: usize, mut facts: Vec<String>, right_w: usize) -> String {
    let mut left = format!(" {}", facts.join("   "));
    let mut name = true;
    while facts.len() > 1 && left.chars().count() + right_w + 2 > cols {
        if std::mem::take(&mut name) { facts.remove(0); } else { facts.pop(); }
        left = format!(" {}", facts.join("   "));
    }
    left
}

fn footer(cols: usize, rows: usize, text: &str) {
    let mut bar = Pane::new(1, rows as u16, cols as u16, 1, 250, 236);
    bar.wrap = false;
    bar.scroll = false;
    bar.set_text(&crust::truncate_ansi(&format!(" {text}"), cols));
    bar.refresh();
}

// ── A picture to a file, for judging the globe without a terminal ──────

fn png(args: &[String], out: Option<&String>) -> i32 {
    let Some(out) = out else { eprintln!("--png needs a file name"); return 2 };
    let flag = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    let mut st = State { ago: 0.0, view: View::at(20.0, 20.0), sel: None, quakes: quakes::cached().0, states_on: true, borders: None };
    if let Some(w) = flag("--when") {
        match parse_when(w) { Some(a) => st.go(a), None => { eprintln!("no such time: {w}"); return 2; } }
    }
    if let Some(f) = flag("--find") {
        if let Some(e) = seek(&mut st, f) { eprintln!("{e}"); return 2; }
    }
    if let Some(at) = flag("--at") {
        let mut p = at.split(',').filter_map(|x| x.trim().parse::<f32>().ok());
        if let (Some(lat), Some(lon)) = (p.next(), p.next()) { st.view = View { lat, lon, zoom: st.view.zoom }; }
    }
    if let Some(z) = flag("--zoom").and_then(|z| z.parse::<f32>().ok()) {
        st.view.zoom_by(z);
    }
    let (cols, rows) = flag("--size").and_then(|s| {
        let (a, b) = s.split_once('x')?;
        Some((a.parse().ok()?, b.parse().ok()?))
    }).unwrap_or((120usize, 50usize));
    st.settle();
    let scene = Scene { ago: st.ago, view: st.view, borders: st.borders.as_ref(), quakes: &st.quakes, sel: st.sel };
    let t = std::time::Instant::now();
    let (canvas, labels) = globe::paint(&scene, cols, rows, Some((10, 20)));
    eprintln!("{}: {} ({}x{} px, {:?})", when(st.ago), map_note(st.ago), canvas.w, canvas.h, t.elapsed());
    for (_, _, l) in &labels { eprintln!("  label: {}", crust::strip_ansi(l)); }
    match std::fs::write(out, canvas.png()) {
        Ok(()) => 0,
        Err(e) => { eprintln!("{out}: {e}"); 1 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_bar_keeps_the_time() {
        let facts = || vec!["Earth".to_string(), "66 million years ago".to_string(), "Cretaceous period".to_string()];
        assert_eq!(bar_left(200, facts(), 60), " Earth   66 million years ago   Cretaceous period");
        assert_eq!(bar_left(110, facts(), 60), " 66 million years ago   Cretaceous period");
        assert_eq!(bar_left(90, facts(), 60), " 66 million years ago");
        assert_eq!(bar_left(40, facts(), 60), " 66 million years ago");
    }

    #[test]
    fn a_year_with_an_event_turns_the_globe_to_it() {
        let mut st = State { ago: 0.0, view: View::at(0.0, -90.0), sel: None, quakes: Vec::new(), states_on: true, borders: None };
        assert!(seek(&mut st, "1279").is_none());
        let i = st.sel.expect("1279 AD has an event");
        let (_, lon) = world::events()[i].place(st.ago).expect("the event has a place");
        assert_eq!(st.view.lon, lon);
        assert!(seek(&mut st, "no such thing at all").is_some());
    }

    #[test]
    fn steps_land_on_round_numbers_and_come_back() {
        assert_eq!(older(66e6), 70e6);
        assert_eq!(younger(66e6), 65e6);
        assert_eq!(older(0.0), ago_of(2020));
        assert_eq!(year_of(older(ago_of(100))), -1, "100 AD steps back to 1 BC");
        assert_eq!(year_of(older(ago_of(-1))), -100);
        assert_eq!(year_of(younger(ago_of(-1))), 1);
        assert_eq!(younger(ago_of(2020)), 0.0);
        assert_eq!(older(world::AGE), world::AGE);
        // From the start to today and back, every step moves.
        let mut a = world::AGE;
        let mut n = 0;
        while a > 0.0 { let b = younger(a); assert!(b < a, "stuck at {a}"); a = b; n += 1; }
        assert!((100..400).contains(&n), "{n} steps");
        while a < world::AGE { let b = older(a); assert!(b > a, "stuck at {a}"); a = b; }
    }

    #[test]
    fn times_read_and_print() {
        assert_eq!(parse_when("66 Ma"), Some(66e6));
        assert_eq!(parse_when("4.5Ga"), Some(4.5e9));
        assert_eq!(year_of(parse_when("1492").unwrap()), 1492);
        assert_eq!(year_of(parse_when("500 BC").unwrap()), -500);
        assert_eq!(parse_when("20,000"), Some(20_000.0));
        assert_eq!(parse_when("tomorrow"), None);
        assert_eq!(when(66e6), "66 million years ago");
        assert_eq!(when(4.54e9), "4.54 billion years ago");
        assert_eq!(when(ago_of(-3200)), "3200 BC");
        assert_eq!(when(315_000.0), "315,000 years ago");
        assert_eq!(when_short(2.58e6), "2.6 Ma");
        assert_eq!(spaced("EarlyMiddleCarboniferous"), "Early Middle Carboniferous");
    }

    #[test]
    fn the_events_step_in_order_and_search_finds_them() {
        let ev = world::events();
        let i = find("chicxulub").expect("Chicxulub");
        assert_eq!(ev[i].ago, 66e6);
        assert!(find("mjolnir").is_some());
        let mut st = State { ago: 0.0, view: View::at(0.0, 0.0), sel: None, quakes: Vec::new(), states_on: true, borders: None };
        let last = before(&st).unwrap();
        assert_eq!(last, ev.len() - 1);
        st.jump(i);
        assert_eq!(st.sel, Some(i));
        assert_eq!(after(&st), Some(i + 1));
        st.settle();
        assert!(st.borders.is_none(), "no states 66 million years ago");
        st.go(ago_of(117));
        st.settle();
        assert!(state_names(st.borders.as_ref().unwrap(), 5).iter().any(|n| n.contains("Roman")));
    }

    #[test]
    fn the_panel_and_timeline_fit() {
        let st = State { ago: 66e6, view: View::at(0.0, 0.0), sel: find("chicxulub"), quakes: Vec::new(), states_on: true, borders: None };
        let p = panel(&st, 40, 30);
        assert!(p.len() <= 30);
        assert!(p.iter().all(|l| crust::display_width(l) <= 41), "{p:?}");
        let t = timeline(&st, 160);
        assert!(t.iter().all(|l| crust::display_width(l) == 160));
        let band = crust::strip_ansi(&t[1]);
        assert!(band.contains("Holocene") || band.contains("Pleistocene"), "{band}");
    }
}
