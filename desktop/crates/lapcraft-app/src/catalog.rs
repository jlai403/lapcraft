use std::collections::HashMap;

use lapcraft_domain::Sample;
use lapcraft_domain::track::{TrackMatch, TrackSignature};
use lapcraft_formats::{CarInfo, decode_car_catalog, decode_track_signatures};

const CAR_CATALOG: &str = include_str!("../assets/car-catalog.json");
const TRACK_SIGNATURES: &str = include_str!("../assets/track-signatures.json");

#[derive(Clone, Debug)]
pub struct Catalog {
    cars: HashMap<i32, CarInfo>,
    tracks: Vec<TrackSignature>,
}

impl Default for Catalog {
    fn default() -> Self {
        Self::new()
    }
}

impl Catalog {
    pub fn new() -> Self {
        Self {
            cars: decode_car_catalog(CAR_CATALOG),
            tracks: decode_track_signatures(TRACK_SIGNATURES),
        }
    }

    pub fn car(&self, code: i32) -> Option<&CarInfo> {
        self.cars.get(&code)
    }

    pub fn car_name(&self, code: i32) -> Option<&str> {
        self.car(code).map(|car| car.name.as_str())
    }

    pub fn track_signatures(&self) -> &[TrackSignature] {
        &self.tracks
    }

    pub fn identify(&self, samples: &[Sample]) -> TrackMatch {
        match TrackSignature::signature_from_samples(samples) {
            Some(signature) => signature.match_against(&self.tracks),
            None => TrackMatch {
                name: None,
                official_id: None,
                candidates: Vec::new(),
            },
        }
    }

    pub fn track_name(&self, samples: &[Sample]) -> Option<String> {
        self.identify(samples).name
    }
}
