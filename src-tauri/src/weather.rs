//! The weather for Icy, from open-meteo.com. Off until the user gives a city; nothing else is sent.
use crate::{dock::{self, Docks}, i18n, update::curl};
use serde::Serialize;
use serde_json::Value;
use std::{sync::Mutex, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};

/// `sky` is a name of WEATHER in icy.js, or empty.
#[derive(Clone, PartialEq, Serialize)]
pub struct Now { pub sky: &'static str, degrees: i64, city: String }

static NOW: Mutex<Option<Now>> = Mutex::new(None);
pub fn now() -> Option<Now> { NOW.lock().unwrap_or_else(|e| e.into_inner()).clone() }
fn set(n: Option<Now>) { *NOW.lock().unwrap_or_else(|e| e.into_inner()) = n; }

/// WMO codes, as open-meteo gives them.
fn sky(code: i64, degrees: f64, day: bool) -> &'static str {
    match code {
        71..=77 | 85 | 86 => "snow",
        51..=67 | 80..=82 | 95..=99 => "rain",
        _ if day && degrees >= 32.0 => "heat",
        0 | 1 if day => "sunny",
        _ => "",
    }
}

fn ask(url: &str) -> Result<Value, String> {
    let bytes = curl(url, "Accept: application/json", None).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn read(city: &str, lat: f64, lon: f64) -> Result<Now, String> {
    let v = ask(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,weather_code,is_day"))?;
    let c = &v["current"];
    let (code, degrees) = c["weather_code"].as_i64().zip(c["temperature_2m"].as_f64()).ok_or("unexpected answer")?;
    Ok(Now { sky: sky(code, degrees, c["is_day"] == 1), degrees: degrees.round() as i64, city: city.into() })
}

fn encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Finds the city, or turns the weather off when empty.
#[tauri::command]
pub async fn set_city(app: AppHandle, city: String) -> Result<(), String> {
    let city: String = city.trim().chars().take(80).collect();
    let (name, lat, lon) = if city.is_empty() { (String::new(), 0.0, 0.0) } else {
        let v = ask(&format!("https://geocoding-api.open-meteo.com/v1/search?count=1&language={}&name={}", if i18n::french() { "fr" } else { "en" }, encoded(&city)))?;
        let r = &v["results"][0];
        let (lat, lon) = r["latitude"].as_f64().zip(r["longitude"].as_f64()).ok_or_else(|| i18n::t("City not found"))?;
        ([&r["name"], &r["country"]].iter().filter_map(|n| n.as_str()).collect::<Vec<_>>().join(", "), lat, lon)
    };
    set(if name.is_empty() { None } else { read(&name, lat, lon).ok() });
    let h = app.clone();
    app.run_on_main_thread(move || { let _ = dock::update(&h, |c| { (c.icy.city, c.icy.latitude, c.icy.longitude) = (name, lat, lon); Ok(()) }); }).map_err(|e| e.to_string())
}

/// Every half hour, and soon after a failure: at sign-in the network may not be there yet.
pub fn watch(app: AppHandle) {
    let mut next = Instant::now();
    loop {
        if Instant::now() >= next {
            let (city, lat, lon) = { let d = app.state::<Docks>(); let s = d.get(); (s.cfg.icy.city.clone(), s.cfg.icy.latitude, s.cfg.icy.longitude) };
            let mut wait = 30;
            if !city.is_empty() { match read(&city, lat, lon) { Ok(n) => set(Some(n)), Err(_) => wait = 3 } }
            next = Instant::now() + Duration::from_secs(wait * 60);
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

pub fn check_rules() {
    assert_eq!([sky(0, 20.0, true), sky(0, 20.0, false), sky(3, 20.0, true), sky(61, 35.0, true), sky(75, -2.0, true), sky(2, 34.0, true)], ["sunny", "", "", "rain", "snow", "heat"]);
    assert_eq!(encoded("Saint-Étienne"), "Saint%2D%C3%89tienne");
}
