use lapcraft_domain::Sample;

const HEADER: &str = "timeMs,speedMps,speedKph,throttle,brake,gear,rpm,positionX,positionY,positionZ,lapCount,lastLapTimeMs,bestLapTimeMs,flags,carCode,fuel,tyreTempFL,tyreTempFR,tyreTempRL,tyreTempRR,steering,currentLapTimeMs";

pub fn export_csv(samples: &[Sample]) -> String {
    let first_time = samples.first().map_or(0, |sample| sample.time_nanos);
    let mut output = String::from(HEADER);
    output.push('\n');
    for sample in samples {
        let time_ms = (sample.time_nanos - first_time) / 1_000_000;
        let steering = sample.steering.map(format_float).unwrap_or_default();
        let fields = [
            time_ms.to_string(),
            format_float(sample.speed_mps),
            format_float(sample.speed_mps * 3.6),
            sample.throttle.to_string(),
            sample.brake.to_string(),
            sample.gear.to_string(),
            format_float(sample.rpm),
            format_float(sample.position_x),
            format_float(sample.position_y),
            format_float(sample.position_z),
            sample.lap_count.to_string(),
            sample.last_lap_time_ms.to_string(),
            sample.best_lap_time_ms.to_string(),
            sample.flags.to_string(),
            sample.car_code.to_string(),
            format_float(sample.fuel),
            format_float(sample.tyre_temp_fl),
            format_float(sample.tyre_temp_fr),
            format_float(sample.tyre_temp_rl),
            format_float(sample.tyre_temp_rr),
            steering,
            sample.current_lap_time_ms.to_string(),
        ];
        output.push_str(&fields.join(","));
        output.push('\n');
    }
    output
}

fn format_float(value: f32) -> String {
    format!("{value:.2}")
}
