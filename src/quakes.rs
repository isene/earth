//! Earthquakes of the past week, magnitude 4.5 and up, from the USGS
//! (public domain). Fetched when earth opens and on `r`, never on a
//! timer, and kept in ~/.earth/quakes.json for half an hour.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

#[cfg(not(target_os = "wasi"))]
const URL: &str = "https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/4.5_week.geojson";
/// A copy younger than this is used as it is.
const FRESH: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug)]
pub struct Quake {
    pub lat: f32,
    pub lon: f32,
    pub mag: f32,
    /// Milliseconds since 1970.
    pub time: i64,
    pub place: String,
}

fn cache() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".earth").join("quakes.json")
}

/// The kept copy, and whether it is young enough to use without asking
/// the USGS again.
pub fn cached() -> (Vec<Quake>, bool) {
    let path = cache();
    let Ok(text) = std::fs::read_to_string(&path) else { return (Vec::new(), false) };
    let age = std::fs::metadata(&path).and_then(|m| m.modified()).ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .unwrap_or(FRESH);
    (parse(&text), age < FRESH)
}

/// Ask the USGS for the week's quakes and keep the answer.
#[cfg(not(target_os = "wasi"))]
pub fn fetch() -> Result<Vec<Quake>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .user_agent(concat!("earth/", env!("CARGO_PKG_VERSION"), " (https://github.com/isene/earth)"))
        .build();
    let text = agent.get(URL).call().map_err(|e| e.to_string())?.into_string().map_err(|e| e.to_string())?;
    let quakes = parse(&text);
    if quakes.is_empty() { return Err("the USGS sent no quakes".into()); }
    let path = cache();
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    let _ = std::fs::write(&path, &text);
    Ok(quakes)
}

/// A web page has no network.
#[cfg(target_os = "wasi")]
pub fn fetch() -> Result<Vec<Quake>, String> {
    Err("there is no network in a web page".into())
}

/// The quakes in a USGS GeoJSON feed, biggest first.
pub fn parse(text: &str) -> Vec<Quake> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { return Vec::new() };
    let mut out: Vec<Quake> = v["features"].as_array().map(|a| a.iter().filter_map(|f| {
        let c = f["geometry"]["coordinates"].as_array()?;
        let p = &f["properties"];
        Some(Quake {
            lon: c.first()?.as_f64()? as f32,
            lat: c.get(1)?.as_f64()? as f32,
            mag: p["mag"].as_f64()? as f32,
            time: p["time"].as_i64()?,
            place: p["place"].as_str().unwrap_or("").to_string(),
        })
    }).collect()).unwrap_or_default();
    out.sort_by(|a, b| b.mag.total_cmp(&a.mag));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_reads_biggest_first() {
        let feed = r#"{"features":[
            {"properties":{"mag":4.6,"time":1764500000000,"place":"10 km S of A"},"geometry":{"coordinates":[140.1,35.2,10]}},
            {"properties":{"mag":6.1,"time":1764400000000,"place":"off the coast of B"},"geometry":{"coordinates":[-72.5,-33.0,25]}},
            {"properties":{"mag":null,"time":1,"place":"x"},"geometry":{"coordinates":[0,0,0]}}]}"#;
        let q = parse(feed);
        assert_eq!(q.len(), 2);
        assert_eq!(q[0].mag, 6.1);
        assert_eq!((q[0].lat, q[0].lon), (-33.0, -72.5));
        assert!(parse("not json").is_empty());
    }
}
