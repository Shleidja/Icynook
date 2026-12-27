//! The weather, for Icy and the date panel, from open-meteo.com. Off until the user gives a city; nothing else is sent.
use crate::{dock::{self, Docks}, i18n, update::curl};
use serde::Serialize;
use serde_json::Value;
use std::{sync::Mutex, time::{Duration, Instant}};
use tauri::{AppHandle, Manager};

/// `sky` is a name of WEATHER in icy.js, or empty. `icon` is one of SKIES in bar.html, or empty.
#[derive(Clone, PartialEq, Serialize)]
pub struct Now { pub sky: &'static str, icon: &'static str, degrees: i64, city: String, country: String, hours: Vec<Hour>, days: Vec<Day> }

/// On the clock of the place. `rain` is its chance, in percent. `day`: the date, YYYY-MM-DD, on the first hour of another day.
#[derive(Clone, PartialEq, Debug, Serialize)]
struct Hour { hour: u8, icon: &'static str, degrees: i64, rain: Option<i64>, day: Option<String> }

/// `date` is YYYY-MM-DD.
#[derive(Clone, PartialEq, Debug, Serialize)]
struct Day { date: String, icon: &'static str, min: i64, max: i64 }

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

fn icon(code: Option<i64>, day: bool) -> &'static str {
    match code.unwrap_or(-1) {
        0 | 1 => if day { "sun" } else { "moon" },
        2 => if day { "partly" } else { "partly-night" },
        3 => "clouds",
        45 | 48 => "fog",
        51..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "storm",
        _ => "",
    }
}

fn degrees(v: &Value) -> Option<i64> { v.as_f64().map(|d| d.round() as i64) }

/// The twelve hours after `now`, two full rows: past midnight, those of the next day.
fn hours(h: &Value, now: &str) -> Vec<Hour> {
    let Some(mut last) = now.get(..10) else { return vec![] };
    h["time"].as_array().into_iter().flatten().enumerate().filter_map(|(i, t)| Some((i, t.as_str()?))).filter(|(_, t)| *t > now)
        .filter_map(|(i, t)| Some((i, t, t.get(11..13)?.parse().ok()?, degrees(&h["temperature_2m"][i])?)))
        .take(12)
        .map(|(i, t, hour, degrees)| {
            let date = t.get(..10).unwrap_or(last);
            let day = (date != last).then(|| date.to_owned());
            last = date;
            Hour { hour, icon: icon(h["weather_code"][i].as_i64(), h["is_day"][i] == 1), degrees, rain: h["precipitation_probability"][i].as_i64(), day }
        }).collect()
}

/// The days after the one of `now`.
fn days(d: &Value, now: &str) -> Vec<Day> {
    let Some(today) = now.get(..10) else { return vec![] };
    d["time"].as_array().into_iter().flatten().enumerate().filter_map(|(i, t)| Some((i, t.as_str()?))).filter(|(_, t)| *t > today)
        .filter_map(|(i, t)| Some(Day { date: t.into(), icon: icon(d["weather_code"][i].as_i64(), true), min: degrees(&d["temperature_2m_min"][i])?, max: degrees(&d["temperature_2m_max"][i])? })).collect()
}

/// What open-meteo answered. Without hours or days, the weather right now is still worth showing.
fn parse(v: &Value, city: &str, country: &str) -> Option<Now> {
    let (c, time) = (&v["current"], v["current"]["time"].as_str().unwrap_or(""));
    let (code, warm, day) = (c["weather_code"].as_i64()?, c["temperature_2m"].as_f64()?, c["is_day"] == 1);
    Some(Now {
        sky: sky(code, warm, day), icon: icon(Some(code), day), degrees: warm.round() as i64, city: city.into(), country: country.into(),
        hours: hours(&v["hourly"], time), days: days(&v["daily"], time),
    })
}

/// The two letters of the country of a place, or nothing: they name a file of ui/flags.
fn country(place: &Value) -> &str {
    place["country_code"].as_str().filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase())).unwrap_or("")
}

/// Among places of the same name, the country of the one at these coordinates.
fn country_at(v: &Value, lat: f64, lon: f64) -> &str {
    let near = |v: &Value, to: f64| v.as_f64().is_some_and(|v| (v - to).abs() < 0.01);
    v["results"].as_array().into_iter().flatten().find(|r| near(&r["latitude"], lat) && near(&r["longitude"], lon)).map_or("", country)
}

fn ask(url: &str) -> Result<Value, String> {
    let bytes = curl(url, "Accept: application/json", None).map_err(|e| e.to_string())?;
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}

fn read(city: &str, country: &str, lat: f64, lon: f64) -> Result<Now, String> {
    let v = ask(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&timezone=auto&forecast_days=7&current=temperature_2m,weather_code,is_day\
        &hourly=temperature_2m,weather_code,precipitation_probability,is_day&daily=weather_code,temperature_2m_min,temperature_2m_max"))?;
    parse(&v, city, country).ok_or("unexpected answer".into())
}

fn search(name: &str, count: u8) -> Result<Value, String> {
    ask(&format!("https://geocoding-api.open-meteo.com/v1/search?count={count}&language={}&name={}", if i18n::french() { "fr" } else { "en" }, encoded(name)))
}

fn encoded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Finds the city, or turns the weather off when empty.
#[tauri::command]
pub async fn set_city(app: AppHandle, city: String) -> Result<(), String> {
    let city: String = city.trim().chars().take(80).collect();
    let (name, code, lat, lon) = if city.is_empty() { (String::new(), String::new(), 0.0, 0.0) } else {
        let v = search(&city, 1)?;
        let r = &v["results"][0];
        let (lat, lon) = r["latitude"].as_f64().zip(r["longitude"].as_f64()).ok_or_else(|| i18n::t("City not found"))?;
        ([&r["name"], &r["country"]].iter().filter_map(|n| n.as_str()).collect::<Vec<_>>().join(", "), country(r).into(), lat, lon)
    };
    set(if name.is_empty() { None } else { read(&name, &code, lat, lon).ok() });
    let h = app.clone();
    app.run_on_main_thread(move || { let _ = dock::update(&h, |c| { (c.icy.city, c.icy.country, c.icy.latitude, c.icy.longitude) = (name, code, lat, lon); Ok(()) }); }).map_err(|e| e.to_string())
}

/// A city saved before the flags has no country: finds it from the saved name and coordinates, without changing the place.
fn find_country(app: &AppHandle, city: &str, lat: f64, lon: f64) -> Result<String, String> {
    let v = search(city.rsplit_once(", ").map_or(city, |(name, _)| name), 100)?;
    let code = country_at(&v, lat, lon).to_owned();
    if !code.is_empty() {
        let (h, city, code) = (app.clone(), city.to_owned(), code.clone());
        // Another city may have been typed meanwhile.
        let _ = app.run_on_main_thread(move || { let _ = dock::update(&h, |c| { if c.icy.city == city { c.icy.country = code } Ok(()) }); });
    }
    Ok(code)
}

/// Every half hour, and soon after a failure: at sign-in the network may not be there yet.
pub fn watch(app: AppHandle) {
    let (mut next, mut looked) = (Instant::now(), false);
    loop {
        if Instant::now() >= next {
            let (city, mut code, lat, lon) = { let d = app.state::<Docks>(); let s = d.get(); let i = &s.cfg.icy; (i.city.clone(), i.country.clone(), i.latitude, i.longitude) };
            if !city.is_empty() && code.is_empty() && !looked { if let Ok(c) = find_country(&app, &city, lat, lon) { (code, looked) = (c, true) } }
            let mut wait = 30;
            if !city.is_empty() { match read(&city, &code, lat, lon) { Ok(n) => set(Some(n)), Err(_) => wait = 3 } }
            next = Instant::now() + Duration::from_secs(wait * 60);
        }
        std::thread::sleep(Duration::from_secs(20));
    }
}

pub fn check_rules() {
    assert_eq!([sky(0, 20.0, true), sky(0, 20.0, false), sky(3, 20.0, true), sky(61, 35.0, true), sky(75, -2.0, true), sky(2, 34.0, true)], ["sunny", "", "", "rain", "snow", "heat"]);
    assert_eq!([0, 1, 2, 3, 45, 55, 81, 86, 96, 7].map(|c| icon(Some(c), true)), ["sun", "sun", "partly", "clouds", "fog", "rain", "rain", "snow", "storm", ""]);
    assert_eq!([icon(Some(0), false), icon(Some(2), false), icon(Some(3), false), icon(None, true)], ["moon", "partly-night", "clouds", ""]);
    // Twelve hours after 21:15, into the next day. An hour without a temperature is left out, a missing chance of rain is not.
    let times: Vec<String> = (0..48).map(|h| format!("2026-12-{}T{:02}:00", 27 + h / 24, h % 24)).collect();
    let v = serde_json::json!({
        "current": { "time": "2026-12-27T21:15", "temperature_2m": -0.4, "weather_code": 2, "is_day": 0 },
        "hourly": { "time": times, "temperature_2m": (0..48).map(|h| (h != 23).then_some(h as f64 / 2.0)).collect::<Vec<_>>(), "weather_code": vec![0; 48], "is_day": vec![0; 48], "precipitation_probability": (0..25).collect::<Vec<_>>() },
        "daily": { "time": ["2026-12-27", "2026-12-28", "2026-12-29"], "weather_code": [0, 71, 0], "temperature_2m_min": [0, -3.6, null], "temperature_2m_max": [1, 2.5, 3] },
    });
    let n = parse(&v, "Lyon, France", "FR").unwrap();
    assert_eq!((n.sky, n.icon, n.degrees, &*n.country), ("", "partly-night", 0, "FR"));
    assert_eq!(n.hours.iter().take(3).map(|h| (h.hour, h.degrees, h.rain, h.day.as_deref())).collect::<Vec<_>>(), [(22, 11, Some(22), None), (0, 12, Some(24), Some("2026-12-28")), (1, 13, None, None)]);
    assert_eq!((n.hours.len(), n.hours.iter().filter(|h| h.day.is_some()).count(), n.hours[11].hour), (12, 1, 10));
    assert_eq!(n.days, [Day { date: "2026-12-28".into(), icon: "snow", min: -4, max: 3 }]);
    assert!(hours(&v["hourly"], "2026-12-27T09:00").iter().all(|h| h.day.is_none()));
    // Neither hours nor days, or no weather at all.
    let n = parse(&serde_json::json!({ "current": { "temperature_2m": 20, "weather_code": 0, "is_day": 1 } }), "", "").unwrap();
    assert!(n.sky == "sunny" && n.hours.is_empty() && n.days.is_empty() && parse(&Value::Null, "", "").is_none());
    // Two places of the same name, one code that is not one.
    let v = serde_json::json!({ "results": [{ "latitude": 48.853, "longitude": 2.349, "country_code": "FR" }, { "latitude": 33.661, "longitude": -95.556, "country_code": "US" }, { "latitude": 1, "longitude": 1, "country_code": "../x" }] });
    assert_eq!([country_at(&v, 33.661, -95.556), country_at(&v, 1.0, 1.0), country_at(&v, 9.0, 9.0), country_at(&Value::Null, 9.0, 9.0)], ["US", "", "", ""]);
    assert_eq!(encoded("Saint-Étienne"), "Saint%2D%C3%89tienne");
}
