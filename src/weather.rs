//! Weather from free public services, looked up only when the user asks about it.
//!
//! Without a city name the location is estimated from the internet connection (ipwho.is).
//! Forecasts and city search come from Open-Meteo. No keys are needed, and none of these
//! services ever receives the Sarvam key.

use reqwest::blocking::Client;
use serde_json::{Value, json};
use std::time::Duration;

pub struct Services {
    pub location: String,
    pub geocoding: String,
    pub forecast: String,
}

impl Default for Services {
    fn default() -> Self {
        Services {
            location: "https://ipwho.is/".into(),
            geocoding: "https://geocoding-api.open-meteo.com/v1/search".into(),
            forecast: "https://api.open-meteo.com/v1/forecast".into(),
        }
    }
}

/// The function the chat model can call.
pub fn tool() -> Value {
    json!({
        "type": "function",
        "function": {
            "name": "get_weather",
            "description": "Current weather and tomorrow's forecast. Call only when the user asks about the weather or where they are.",
            "parameters": {
                "type": "object",
                "properties": {
                    "city": { "type": "string", "description": "City name in English. Leave out for the user's own location." }
                }
            }
        }
    })
}

fn describe(code: u64) -> &'static str {
    match code {
        0 => "clear sky",
        1 | 2 => "partly cloudy",
        3 => "overcast",
        45 | 48 => "fog",
        51..=57 => "drizzle",
        61..=67 => "rain",
        71..=77 => "snow",
        80..=82 => "rain showers",
        85 | 86 => "snow showers",
        95..=99 => "thunderstorm",
        _ => "unsettled",
    }
}

fn get(http: &Client, url: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    let response = http.get(url).query(query).send().map_err(|e| e.to_string())?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!("the service answered {status}"));
    }
    response.json().map_err(|e| e.to_string())
}

fn lookup(services: &Services, city: Option<&str>) -> Result<String, String> {
    let http = crate::net::client()
        .timeout(Duration::from_secs(15))
        .user_agent("vrtalk")
        .https_only(!cfg!(test))
        .build()
        .map_err(|e| e.to_string())?;

    let (place, lat, lon, note) = match city {
        Some(city) => {
            let found = get(&http, &services.geocoding, &[("name", city), ("count", "1"), ("language", "en")])?;
            let hit = &found["results"][0];
            let (Some(lat), Some(lon)) = (hit["latitude"].as_f64(), hit["longitude"].as_f64()) else {
                return Err(format!("no place called '{city}' was found"));
            };
            let name = hit["name"].as_str().unwrap_or(city);
            let country = hit["country"].as_str().unwrap_or("");
            (format!("{name}, {country}"), lat, lon, "")
        }
        None => {
            let here = get(&http, &services.location, &[("fields", "success,city,region,country,latitude,longitude")])?;
            let (Some(lat), Some(lon)) = (here["latitude"].as_f64(), here["longitude"].as_f64()) else {
                return Err("the location could not be worked out; ask which city they are in".into());
            };
            let part = |k: &str| here[k].as_str().unwrap_or("").to_string();
            let place = format!("{}, {}, {}", part("city"), part("region"), part("country"));
            (place, lat, lon, " (estimated from the internet connection, so it may be a nearby city)")
        }
    };

    let data = get(
        &http,
        &services.forecast,
        &[
            ("latitude", lat.to_string().as_str()),
            ("longitude", lon.to_string().as_str()),
            ("current", "temperature_2m,apparent_temperature,relative_humidity_2m,weather_code,wind_speed_10m"),
            ("daily", "temperature_2m_max,temperature_2m_min,precipitation_probability_max,weather_code"),
            ("forecast_days", "2"),
            ("timezone", "auto"),
        ],
    )?;
    let now = &data["current"];
    let Some(temperature) = now["temperature_2m"].as_f64() else {
        return Err("the forecast had no temperature".into());
    };
    let n = |v: &Value| v.as_f64().map_or_else(|| "unknown".to_string(), |x| format!("{x:.0}"));
    let day = |i: usize| {
        let d = &data["daily"];
        format!(
            "{}, {} to {} C, {}% chance of rain",
            describe(d["weather_code"][i].as_u64().unwrap_or(99)),
            n(&d["temperature_2m_min"][i]),
            n(&d["temperature_2m_max"][i]),
            n(&d["precipitation_probability_max"][i]),
        )
    };
    Ok(format!(
        "Place: {place}{note}. Now: {temperature:.0} C (feels like {} C), {}, humidity {}%, wind {} km/h. Today: {}. Tomorrow: {}.",
        n(&now["apparent_temperature"]),
        describe(now["weather_code"].as_u64().unwrap_or(99)),
        n(&now["relative_humidity_2m"]),
        n(&now["wind_speed_10m"]),
        day(0),
        day(1),
    ))
}

/// Runs a tool call; the returned text goes back to the model.
pub fn run(services: &Services, arguments: &str) -> String {
    let args: Value = serde_json::from_str(arguments).unwrap_or(Value::Null);
    let city = args["city"].as_str().map(str::trim).filter(|c| !c.is_empty());
    lookup(services, city).unwrap_or_else(|e| format!("Error: {e}."))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Talks to the real Open-Meteo service: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn live_city_forecast() {
        let report = run(&Services::default(), r#"{"city":"London"}"#);
        println!("{report}");
        assert!(report.starts_with("Place: London"));
    }
}
