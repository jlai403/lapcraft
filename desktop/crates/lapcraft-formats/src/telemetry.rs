use lapcraft_domain::Sample;
use thiserror::Error;

const HEADER_SIZE: usize = 32;
const SAMPLE_SIZE_V1: usize = 79;
const SAMPLE_SIZE_V2: usize = 76;
const VERSION_V1: u16 = 1;
const VERSION_V2: u16 = 2;
const SAMPLE_RATE_HZ: u16 = 60;
const MAX_SAMPLES: usize = 15 * 60 * 60;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum TelemetryError {
    #[error("telemetry header truncated")]
    Truncated,
    #[error("bad telemetry magic")]
    BadMagic,
    #[error("unsupported telemetry version")]
    UnsupportedVersion,
    #[error("bad telemetry header size")]
    BadHeaderSize,
    #[error("negative sample count")]
    NegativeSampleCount,
    #[error("bad telemetry length")]
    BadLength,
    #[error("too many samples")]
    TooManySamples,
}

pub fn validate_telemetry_header(bytes: &[u8]) -> Result<(u16, usize), TelemetryError> {
    if bytes.len() < HEADER_SIZE {
        return Err(TelemetryError::Truncated);
    }
    if &bytes[0..4] != b"G7LP" {
        return Err(TelemetryError::BadMagic);
    }
    let version = u16::from_le_bytes(bytes[4..6].try_into().expect("version"));
    if version != VERSION_V1 && version != VERSION_V2 {
        return Err(TelemetryError::UnsupportedVersion);
    }
    let header_size = u16::from_le_bytes(bytes[6..8].try_into().expect("header size"));
    if header_size as usize != HEADER_SIZE {
        return Err(TelemetryError::BadHeaderSize);
    }
    let sample_count = i32::from_le_bytes(bytes[8..12].try_into().expect("sample count"));
    if sample_count < 0 {
        return Err(TelemetryError::NegativeSampleCount);
    }
    let sample_count = sample_count as usize;
    let sample_size = if version == VERSION_V2 {
        SAMPLE_SIZE_V2
    } else {
        SAMPLE_SIZE_V1
    };
    if bytes.len() != HEADER_SIZE + sample_count * sample_size {
        return Err(TelemetryError::BadLength);
    }
    if sample_count > MAX_SAMPLES {
        return Err(TelemetryError::TooManySamples);
    }
    Ok((version, sample_count))
}

pub fn encode_telemetry(samples: &[Sample]) -> Vec<u8> {
    let mut bytes = vec![0u8; HEADER_SIZE + samples.len() * SAMPLE_SIZE_V2];
    bytes[0..4].copy_from_slice(b"G7LP");
    bytes[4..6].copy_from_slice(&VERSION_V2.to_le_bytes());
    bytes[6..8].copy_from_slice(&(HEADER_SIZE as u16).to_le_bytes());
    bytes[8..12].copy_from_slice(&(samples.len() as i32).to_le_bytes());
    bytes[12..14].copy_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
    bytes[16..24].copy_from_slice(
        &samples
            .first()
            .map_or(0, |sample| sample.time_nanos)
            .to_le_bytes(),
    );
    bytes[24..32].copy_from_slice(
        &samples
            .last()
            .map_or(0, |sample| sample.time_nanos)
            .to_le_bytes(),
    );

    let mut offset = HEADER_SIZE;
    for sample in samples {
        let start = offset;
        bytes[offset..offset + 8].copy_from_slice(&sample.time_nanos.to_le_bytes());
        offset += 8;
        bytes[offset..offset + 4].copy_from_slice(&sample.speed_mps.to_le_bytes());
        offset += 4;
        bytes[offset] = sample.throttle as u8;
        offset += 1;
        bytes[offset] = sample.brake as u8;
        offset += 1;
        bytes[offset] = sample.gear as u8;
        offset += 1;
        bytes[offset..offset + 4].copy_from_slice(&sample.rpm.to_le_bytes());
        offset += 4;
        for value in [sample.position_x, sample.position_y, sample.position_z] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            offset += 4;
        }
        bytes[offset..offset + 2].copy_from_slice(&(sample.lap_count as i16).to_le_bytes());
        offset += 2;
        bytes[offset..offset + 4].copy_from_slice(&sample.last_lap_time_ms.to_le_bytes());
        offset += 4;
        bytes[offset..offset + 4].copy_from_slice(&sample.best_lap_time_ms.to_le_bytes());
        offset += 4;
        bytes[offset..offset + 2].copy_from_slice(&(sample.flags as i16).to_le_bytes());
        offset += 2;
        bytes[offset..offset + 4].copy_from_slice(&sample.car_code.to_le_bytes());
        offset += 4;
        bytes[offset..offset + 4].copy_from_slice(&sample.fuel.to_le_bytes());
        offset += 4;
        for value in [
            sample.tyre_temp_fl,
            sample.tyre_temp_fr,
            sample.tyre_temp_rl,
            sample.tyre_temp_rr,
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            offset += 4;
        }
        bytes[offset] = u8::from(sample.steering.is_some());
        offset += 1;
        bytes[offset..offset + 4].copy_from_slice(&sample.steering.unwrap_or(0.0).to_le_bytes());
        offset += 4;
        bytes[offset..offset + 4].copy_from_slice(&sample.current_lap_time_ms.to_le_bytes());
        offset += 4;
        debug_assert_eq!(offset - start, SAMPLE_SIZE_V2);
    }
    bytes
}

pub fn decode_telemetry(bytes: &[u8]) -> Result<Vec<Sample>, TelemetryError> {
    let (version, sample_count) = validate_telemetry_header(bytes)?;
    let sample_size = if version == VERSION_V2 {
        SAMPLE_SIZE_V2
    } else {
        SAMPLE_SIZE_V1
    };
    let mut samples = Vec::with_capacity(sample_count);
    let mut offset = HEADER_SIZE;
    for _ in 0..sample_count {
        let time_nanos = i64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("time"));
        offset += 8;
        let speed_mps = read_f32(bytes, &mut offset);
        let throttle = i32::from(bytes[offset]);
        offset += 1;
        let brake = i32::from(bytes[offset]);
        offset += 1;
        let gear = i32::from(bytes[offset] as i8);
        offset += 1;
        let rpm = read_f32(bytes, &mut offset);
        let position_x = read_f32(bytes, &mut offset);
        let position_y = read_f32(bytes, &mut offset);
        let position_z = read_f32(bytes, &mut offset);
        let lap_count = i32::from(i16::from_le_bytes(
            bytes[offset..offset + 2].try_into().expect("lap count"),
        ));
        offset += 2;
        let last_lap_time_ms = read_i32(bytes, &mut offset);
        let best_lap_time_ms = read_i32(bytes, &mut offset);
        let flags = i32::from(u16::from_le_bytes(
            bytes[offset..offset + 2].try_into().expect("flags"),
        ));
        offset += 2;
        let car_code = read_i32(bytes, &mut offset);
        let fuel = read_f32(bytes, &mut offset);
        let tyre_temp_fl = read_f32(bytes, &mut offset);
        let tyre_temp_fr = read_f32(bytes, &mut offset);
        let tyre_temp_rl = read_f32(bytes, &mut offset);
        let tyre_temp_rr = read_f32(bytes, &mut offset);
        let (packet_id, steering) = if version == VERSION_V2 {
            let present = bytes[offset];
            offset += 1;
            let raw = read_f32(bytes, &mut offset);
            (0, (present == 1).then_some(raw))
        } else {
            let packet_id = read_i32(bytes, &mut offset);
            let raw = read_f32(bytes, &mut offset);
            (packet_id, Some(raw))
        };
        let current_lap_time_ms = read_i32(bytes, &mut offset);
        samples.push(Sample {
            time_nanos,
            speed_mps,
            throttle,
            brake,
            gear,
            rpm,
            position_x,
            position_y,
            position_z,
            lap_count,
            best_lap_time_ms,
            last_lap_time_ms,
            flags,
            car_code,
            fuel,
            tyre_temp_fl,
            tyre_temp_fr,
            tyre_temp_rl,
            tyre_temp_rr,
            packet_id,
            steering,
            current_lap_time_ms,
        });
        debug_assert_eq!(offset, HEADER_SIZE + samples.len() * sample_size);
    }
    if version == VERSION_V1 {
        let has_any = samples
            .iter()
            .any(|sample| sample.steering.is_some_and(|value| value != 0.0));
        if !has_any {
            for sample in &mut samples {
                sample.steering = None;
            }
        }
    }
    Ok(samples)
}

fn read_f32(bytes: &[u8], offset: &mut usize) -> f32 {
    let value = f32::from_le_bytes(bytes[*offset..*offset + 4].try_into().expect("float"));
    *offset += 4;
    value
}

fn read_i32(bytes: &[u8], offset: &mut usize) -> i32 {
    let value = i32::from_le_bytes(bytes[*offset..*offset + 4].try_into().expect("int"));
    *offset += 4;
    value
}
