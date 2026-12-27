use serde::{Deserialize, Serialize};

use lapcraft_domain::track::{TrackPoint, TrackSignature};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct CarInfo {
    pub code: i32,
    pub name: String,
    #[serde(rename = "class", default)]
    pub car_class: Option<String>,
    #[serde(default)]
    pub manufacturer: Option<String>,
}

#[derive(Deserialize)]
struct CarCatalogFile {
    #[serde(default)]
    cars: Vec<CarInfo>,
}

pub fn decode_car_catalog(text: &str) -> std::collections::HashMap<i32, CarInfo> {
    serde_json::from_str::<CarCatalogFile>(text)
        .map(|file| file.cars.into_iter().map(|car| (car.code, car)).collect())
        .unwrap_or_default()
}

#[derive(Deserialize)]
struct SignatureFile {
    #[serde(default)]
    signatures: Vec<SignatureDto>,
}

#[derive(Deserialize)]
struct SignatureDto {
    #[serde(default)]
    official_id: String,
    #[serde(default)]
    official_name: String,
    length_m: f64,
    min_x: f64,
    max_x: f64,
    min_z: f64,
    max_z: f64,
    #[serde(default)]
    path: Option<Vec<Vec<f64>>>,
    #[serde(default)]
    reverse: Option<ReverseDto>,
}

#[derive(Deserialize)]
struct ReverseDto {
    #[serde(default)]
    official_name: String,
}

pub fn decode_track_signatures(text: &str) -> Vec<TrackSignature> {
    let Ok(file) = serde_json::from_str::<SignatureFile>(text) else {
        return Vec::new();
    };
    file.signatures
        .into_iter()
        .map(|dto| TrackSignature {
            official_id: dto.official_id,
            name: dto.official_name,
            length_m: dto.length_m,
            min_x: dto.min_x,
            max_x: dto.max_x,
            min_z: dto.min_z,
            max_z: dto.max_z,
            path: dto
                .path
                .unwrap_or_default()
                .into_iter()
                .filter_map(|point| {
                    (point.len() == 2).then(|| TrackPoint {
                        x: point[0],
                        z: point[1],
                    })
                })
                .collect(),
            reverse_name: dto
                .reverse
                .map_or(String::new(), |reverse| reverse.official_name),
        })
        .collect()
}
