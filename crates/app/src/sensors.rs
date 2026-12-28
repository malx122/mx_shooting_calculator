//! The device's position and compass, where there are any: in the browser
//! (a phone's GPS and compass, after the hunter allows them). The desktop
//! has neither, so places are searched for by name, and positions and
//! bearings typed, there.

use eframe::egui;

use crate::weather::Place;

/// Whether the device can say where it is.
pub fn can_locate() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::can_locate();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Finds where the device is; `done` gets the place (or why not).
pub fn locate(done: impl Fn(Result<Place, String>) + 'static) {
    #[cfg(target_arch = "wasm32")]
    crate::web::locate(move |position| {
        done(position.map(|(latitude, longitude)| Place {
            name: crate::i18n::trf!(
                "Your position ({latitude:.2}° N, {longitude:.2}° E)",
                latitude = latitude,
                longitude = longitude
            ),
            latitude,
            longitude,
            region: None,
            country_code: None,
        }))
    });
    #[cfg(not(target_arch = "wasm32"))]
    done(Err(crate::i18n::tr(
        "this device can't tell where it is; search for a place",
    )
    .into()));
}

/// Where the device is, and how far off that may be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fix {
    pub latitude: f64,
    pub longitude: f64,
    /// Metres, as the device says; `None` when it doesn't.
    pub accuracy_m: Option<f64>,
}

#[cfg(target_arch = "wasm32")]
fn fix_of((latitude, longitude, accuracy_m): crate::web::Fix) -> Fix {
    Fix {
        latitude,
        longitude,
        accuracy_m,
    }
}

/// Finds where the device is, afresh and as exactly as it can: for marking
/// a spot. `done` gets the position (or why not).
pub fn fix(done: impl Fn(Result<Fix, String>) + 'static) {
    #[cfg(target_arch = "wasm32")]
    crate::web::position(true, move |fix| done(fix.map(fix_of)));
    #[cfg(not(target_arch = "wasm32"))]
    done(Err(crate::i18n::tr(
        "this device can't tell where it is; type the position",
    )
    .into()));
}

/// Starts following where the device is as it moves (the browser may ask
/// the hunter first); the answers come in `followed`.
pub fn follow(context: egui::Context) {
    #[cfg(target_arch = "wasm32")]
    crate::web::follow(context);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = context;
}

/// The latest position while following, or why there is none.
pub fn followed() -> Option<Result<Fix, String>> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::followed().map(|fix| fix.map(fix_of));
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// Stops following where the device is.
pub fn stop_following() {
    #[cfg(target_arch = "wasm32")]
    crate::web::stop_following();
}

/// How many minutes the device's clock is ahead of UTC at a moment, where
/// the device says (in the browser).
pub fn utc_offset_minutes(unix_ms: i64) -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    return Some(crate::web::utc_offset_minutes(unix_ms));
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = unix_ms;
        None
    }
}

/// The time zone the device's clock is set to ("Europe/Stockholm"), where
/// the device says. Read on the device, sent nowhere: it only helps guess
/// whose hunting rules to show.
pub fn time_zone() -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::time_zone();
    #[cfg(all(unix, not(target_arch = "wasm32")))]
    {
        if let Ok(zone) = std::env::var("TZ")
            && let Some(name) = zone_name(&zone)
        {
            return Some(name);
        }
        // The system's zone is a link into its zone files.
        let link = std::fs::read_link("/etc/localtime").ok()?;
        zone_name(&link.to_string_lossy())
    }
    #[cfg(not(any(unix, target_arch = "wasm32")))]
    None
}

/// "Europe/Stockholm" from a zone name or a path into the zone files.
#[cfg(any(test, all(unix, not(target_arch = "wasm32"))))]
fn zone_name(text: &str) -> Option<String> {
    let text = text.trim_start_matches(':');
    let name = match text.rsplit_once("zoneinfo/") {
        Some((_, name)) => name,
        None => text,
    };
    let known = name.contains('/')
        && !name.starts_with('/')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_-+".contains(c));
    known.then(|| name.to_owned())
}

/// Whether the device has a compass (a phone in the browser).
pub fn has_compass() -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::web::tilt_supported();
    #[cfg(not(target_arch = "wasm32"))]
    false
}

/// Starts reading the compass (the browser may ask the hunter first).
pub fn start_compass(context: egui::Context) {
    #[cfg(target_arch = "wasm32")]
    crate::web::start_tilt(context);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = context;
}

/// Where the phone's top edge points, degrees from north, once known.
pub fn heading() -> Option<f64> {
    #[cfg(target_arch = "wasm32")]
    return crate::web::heading();
    #[cfg(not(target_arch = "wasm32"))]
    None
}

#[cfg(test)]
mod tests {
    use super::zone_name;

    #[test]
    fn the_zone_is_read_from_a_name_or_a_link() {
        let stockholm = Some("Europe/Stockholm".to_owned());
        assert_eq!(zone_name("Europe/Stockholm"), stockholm);
        assert_eq!(zone_name(":Europe/Stockholm"), stockholm);
        assert_eq!(
            zone_name("/var/db/timezone/zoneinfo/Europe/Stockholm"),
            stockholm
        );
        assert_eq!(
            zone_name("/usr/share/zoneinfo/America/Argentina/Ushuaia"),
            Some("America/Argentina/Ushuaia".to_owned())
        );
        assert_eq!(zone_name("CET-1CEST,M3.5.0,M10.5.0/3"), None);
        assert_eq!(zone_name("UTC"), None);
        assert_eq!(zone_name("/etc/localtime"), None);
    }
}
