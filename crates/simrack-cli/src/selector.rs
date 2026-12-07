//! Device selection: exact id, raw UDID/AVD name, exact name, or a unique
//! case-insensitive prefix.

use simrack_core::{Device, DeviceId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectError {
    NotFound(String),
    Ambiguous {
        selector: String,
        candidates: Vec<(DeviceId, String)>,
    },
}

pub fn select(devices: &[Device], selector: &str) -> Result<DeviceId, SelectError> {
    let selector = selector.trim();
    let candidates = |matches: &[&Device]| -> Vec<(DeviceId, String)> {
        matches
            .iter()
            .map(|device| (device.id.clone(), device.name.clone()))
            .collect()
    };

    if let Ok(id) = selector.parse::<DeviceId>() {
        if devices.iter().any(|device| device.id == id) {
            return Ok(id);
        }
    }

    let exact_value: Vec<&Device> = devices
        .iter()
        .filter(|device| device.id.value() == selector)
        .collect();
    match exact_value.len() {
        0 => {}
        1 => return Ok(exact_value[0].id.clone()),
        _ => {
            return Err(SelectError::Ambiguous {
                selector: selector.to_string(),
                candidates: candidates(&exact_value),
            });
        }
    }

    let exact_name: Vec<&Device> = devices
        .iter()
        .filter(|device| device.name == selector)
        .collect();
    match exact_name.len() {
        0 => {}
        1 => return Ok(exact_name[0].id.clone()),
        _ => {
            return Err(SelectError::Ambiguous {
                selector: selector.to_string(),
                candidates: candidates(&exact_name),
            });
        }
    }

    let needle = selector.to_lowercase();
    let matches: Vec<&Device> = devices
        .iter()
        .filter(|device| {
            device.name.to_lowercase().starts_with(&needle)
                || device.id.to_string().to_lowercase().starts_with(&needle)
                || device.id.value().to_lowercase().starts_with(&needle)
        })
        .collect();

    match matches.len() {
        0 => Err(SelectError::NotFound(selector.to_string())),
        1 => Ok(matches[0].id.clone()),
        _ => Err(SelectError::Ambiguous {
            selector: selector.to_string(),
            candidates: candidates(&matches),
        }),
    }
}
