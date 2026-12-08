//! Validated simulated GPS coordinates and the default saved spots.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::SimError;

/// A point the user asked a device to simulate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Location {
    pub latitude: f64,
    pub longitude: f64,
}

impl Location {
    /// Validate a coordinate pair. Latitude is -90..=90, longitude is
    /// -180..=180, and both must be finite.
    pub fn new(latitude: f64, longitude: f64) -> Result<Self, SimError> {
        if !latitude.is_finite() || !longitude.is_finite() {
            return Err(SimError::InvalidInput(
                "latitude and longitude must be finite numbers".to_string(),
            ));
        }
        if !(-90.0..=90.0).contains(&latitude) {
            return Err(SimError::InvalidInput(format!(
                "latitude {latitude} must be between -90 and 90"
            )));
        }
        if !(-180.0..=180.0).contains(&longitude) {
            return Err(SimError::InvalidInput(format!(
                "longitude {longitude} must be between -180 and 180"
            )));
        }
        Ok(Self {
            latitude,
            longitude,
        })
    }

    /// The `lat,lon` form `simctl location set` expects.
    pub fn simctl_arg(self) -> String {
        format!("{},{}", self.latitude, self.longitude)
    }
}

impl fmt::Display for Location {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{},{}", self.latitude, self.longitude)
    }
}

/// A named coordinate persisted in `config.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedSpot {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl SavedSpot {
    pub fn new(name: impl Into<String>, latitude: f64, longitude: f64) -> Self {
        Self {
            name: name.into(),
            latitude,
            longitude,
        }
    }

    pub fn location(&self) -> Result<Location, SimError> {
        Location::new(self.latitude, self.longitude)
    }
}

/// Spots shipped in a fresh config. Coordinates are the public landmarks.
pub fn default_saved_spots() -> Vec<SavedSpot> {
    vec![
        SavedSpot::new("Golden Gate Bridge", 37.8199, -122.4783),
        SavedSpot::new("Times Square", 40.7580, -73.9855),
        SavedSpot::new("Tokyo Station", 35.6812, 139.7671),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_validation_table() {
        let valid = [
            (0.0, 0.0),
            (90.0, 180.0),
            (-90.0, -180.0),
            (37.8199, -122.4783),
        ];
        for (lat, lon) in valid {
            assert!(Location::new(lat, lon).is_ok(), "{lat},{lon}");
        }

        let invalid = [
            (90.1, 0.0),
            (-90.1, 0.0),
            (0.0, 180.1),
            (0.0, -180.1),
            (f64::NAN, 0.0),
            (0.0, f64::NAN),
            (f64::INFINITY, 0.0),
            (0.0, f64::NEG_INFINITY),
        ];
        for (lat, lon) in invalid {
            assert!(
                matches!(Location::new(lat, lon), Err(SimError::InvalidInput(_))),
                "{lat},{lon} should be rejected"
            );
        }
    }

    #[test]
    fn simctl_argument_is_lat_then_lon() {
        let location = Location::new(37.8199, -122.4783).unwrap();
        assert_eq!(location.simctl_arg(), "37.8199,-122.4783");
    }

    #[test]
    fn default_spots_have_real_landmark_coordinates() {
        let spots = default_saved_spots();
        let names: Vec<&str> = spots.iter().map(|spot| spot.name.as_str()).collect();
        assert_eq!(
            names,
            ["Golden Gate Bridge", "Times Square", "Tokyo Station"]
        );

        let bridge = &spots[0];
        assert!((bridge.latitude - 37.8199).abs() < 0.001);
        assert!((bridge.longitude + 122.4783).abs() < 0.001);

        let tokyo = &spots[2];
        assert!((tokyo.latitude - 35.6812).abs() < 0.001);
        assert!((tokyo.longitude - 139.7671).abs() < 0.001);

        for spot in spots {
            assert!(spot.location().is_ok(), "{spot:?}");
        }
    }

    #[test]
    fn saved_spot_roundtrip_contract() {
        let spot = SavedSpot::new("Custom", 12.3456, -78.9012);
        assert_eq!(spot.location().unwrap().simctl_arg(), "12.3456,-78.9012");
    }
}
