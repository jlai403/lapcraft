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
