use std::f32::consts::PI;

use crate::model::Sample;

const STEERING_OFFSET: usize = 0x128;
const STEERING_END: usize = STEERING_OFFSET + 4;

pub struct PacketAParser;

impl PacketAParser {
    pub fn parse(decrypted: &[u8], received_at_nanos: i64) -> Sample {
        let float = |offset: usize| {
            f32::from_le_bytes(
                decrypted[offset..offset + 4]
                    .try_into()
                    .expect("float field"),
            )
        };
        let i32_at = |offset: usize| {
            i32::from_le_bytes(decrypted[offset..offset + 4].try_into().expect("int field"))
        };
        let i16_at = |offset: usize| {
            i16::from_le_bytes(
                decrypted[offset..offset + 2]
                    .try_into()
                    .expect("short field"),
            )
        };
        Sample {
            time_nanos: received_at_nanos,
            speed_mps: float(0x4C),
            throttle: decrypted[0x91] as i32,
            brake: decrypted[0x92] as i32,
            gear: decrypted[0x90] as i32 & 0x0F,
            rpm: float(0x3C),
            position_x: float(0x04),
            position_y: float(0x08),
            position_z: float(0x0C),
            lap_count: i32::from(i16_at(0x74)),
            best_lap_time_ms: i32_at(0x78),
            last_lap_time_ms: i32_at(0x7C),
            flags: i32::from(i16_at(0x8E) as u16),
            car_code: i32_at(0x124),
            fuel: float(0x44),
            tyre_temp_fl: float(0x60),
            tyre_temp_fr: float(0x64),
            tyre_temp_rl: float(0x68),
            tyre_temp_rr: float(0x6C),
            packet_id: i32_at(0x70),
            steering: steering(decrypted, float),
            current_lap_time_ms: 0,
        }
    }
}

fn steering(decrypted: &[u8], float: impl Fn(usize) -> f32) -> Option<f32> {
    if decrypted.len() < STEERING_END {
        return None;
    }
    let radians = float(STEERING_OFFSET);
    if !radians.is_finite() {
        return None;
    }
    Some((radians / PI).clamp(-1.0, 1.0))
}
