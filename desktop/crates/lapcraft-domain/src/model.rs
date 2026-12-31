#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub time_nanos: i64,
    pub speed_mps: f32,
    pub throttle: i32,
    pub brake: i32,
    pub gear: i32,
    pub rpm: f32,
    pub position_x: f32,
    pub position_y: f32,
    pub position_z: f32,
    pub lap_count: i32,
    pub best_lap_time_ms: i32,
    pub last_lap_time_ms: i32,
    pub flags: i32,
    pub car_code: i32,
    pub fuel: f32,
    pub tyre_temp_fl: f32,
    pub tyre_temp_fr: f32,
    pub tyre_temp_rl: f32,
    pub tyre_temp_rr: f32,
    pub packet_id: i32,
    pub steering: Option<f32>,
    pub current_lap_time_ms: i32,
}

impl Sample {
    pub fn test_sample(time_nanos: i64, lap_count: i32, packet_id: i32) -> Self {
        Self {
            time_nanos,
            speed_mps: 0.0,
            throttle: 0,
            brake: 0,
            gear: 1,
            rpm: 0.0,
            position_x: 0.0,
            position_y: 0.0,
            position_z: 0.0,
            lap_count,
            best_lap_time_ms: 0,
            last_lap_time_ms: 0,
            flags: 1,
            car_code: 3474,
            fuel: 0.0,
            tyre_temp_fl: 0.0,
            tyre_temp_fr: 0.0,
            tyre_temp_rl: 0.0,
            tyre_temp_rr: 0.0,
            packet_id,
            steering: Some(0.0),
            current_lap_time_ms: 0,
        }
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) fn sample_from_out(out: lapcraft_blood::SampleOut) -> Sample {
    Sample {
        time_nanos: out.time_nanos,
        speed_mps: out.speed_mps,
        throttle: out.throttle,
        brake: out.brake,
        gear: out.gear,
        rpm: out.rpm,
        position_x: out.position_x,
        position_y: out.position_y,
        position_z: out.position_z,
        lap_count: out.lap_count,
        best_lap_time_ms: out.best_lap_time_ms,
        last_lap_time_ms: out.last_lap_time_ms,
        flags: out.flags,
        car_code: out.car_code,
        fuel: out.fuel,
        tyre_temp_fl: out.tyre_temp_fl,
        tyre_temp_fr: out.tyre_temp_fr,
        tyre_temp_rl: out.tyre_temp_rl,
        tyre_temp_rr: out.tyre_temp_rr,
        packet_id: out.packet_id,
        steering: if out.has_steering != 0 {
            Some(out.steering)
        } else {
            None
        },
        current_lap_time_ms: out.current_lap_time_ms,
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(crate) fn sample_to_out(sample: &Sample) -> lapcraft_blood::SampleOut {
    lapcraft_blood::SampleOut {
        time_nanos: sample.time_nanos,
        speed_mps: sample.speed_mps,
        throttle: sample.throttle,
        brake: sample.brake,
        gear: sample.gear,
        rpm: sample.rpm,
        position_x: sample.position_x,
        position_y: sample.position_y,
        position_z: sample.position_z,
        lap_count: sample.lap_count,
        best_lap_time_ms: sample.best_lap_time_ms,
        last_lap_time_ms: sample.last_lap_time_ms,
        flags: sample.flags,
        car_code: sample.car_code,
        fuel: sample.fuel,
        tyre_temp_fl: sample.tyre_temp_fl,
        tyre_temp_fr: sample.tyre_temp_fr,
        tyre_temp_rl: sample.tyre_temp_rl,
        tyre_temp_rr: sample.tyre_temp_rr,
        packet_id: sample.packet_id,
        has_steering: if sample.steering.is_some() { 1 } else { 0 },
        steering: sample.steering.unwrap_or(0.0),
        current_lap_time_ms: sample.current_lap_time_ms,
    }
}
