use lapcraft_domain::Sample;
use lapcraft_domain::packet::PacketAParser;
use lapcraft_domain::protocol::{DecodeResult, Gt7Decoder, Gt7PacketFormat, TelemetryDecoder};
use lapcraft_domain::salsa20::apply_xor;

const KEY: &[u8; 32] = b"Simulator Interface Packet GT7 v";
const MAGIC: u32 = 0x4737_5330;

fn packet(
    format: Gt7PacketFormat,
    lap_count: i16,
    magic: u32,
    speed: f32,
    last_lap_ms: i32,
    packet_id: i32,
) -> Vec<u8> {
    let mut plain = vec![0u8; format.size()];
    plain[0..4].copy_from_slice(&magic.to_le_bytes());
    plain[0x4C..0x50].copy_from_slice(&speed.to_le_bytes());
    plain[0x70..0x74].copy_from_slice(&packet_id.to_le_bytes());
    plain[0x74..0x76].copy_from_slice(&lap_count.to_le_bytes());
    plain[0x7C..0x80].copy_from_slice(&last_lap_ms.to_le_bytes());
    let iv1: u32 = 0x1122_3344;
    let iv2 = iv1 ^ format.xor();
    let mut nonce = [0u8; 8];
    nonce[0..4].copy_from_slice(&iv2.to_le_bytes());
    nonce[4..8].copy_from_slice(&iv1.to_le_bytes());
    let mut encrypted = apply_xor(KEY, &nonce, &plain);
    encrypted[0x40..0x44].copy_from_slice(&iv1.to_le_bytes());
    encrypted
}

#[test]
fn decrypts_a_valid_packet() {
    let encrypted = packet(Gt7PacketFormat::A, 2, MAGIC, 42.5, 90_000, 7);
    let plain = lapcraft_domain::protocol::decrypt(&encrypted).expect("decrypt");
    assert_eq!(u32::from_le_bytes(plain[0..4].try_into().unwrap()), MAGIC);
    assert_eq!(
        f32::from_le_bytes(plain[0x4C..0x50].try_into().unwrap()),
        42.5
    );
}

#[test]
fn rejects_short_and_bad_magic() {
    assert!(lapcraft_domain::protocol::decrypt(&[0u8; 10]).is_none());
    assert!(
        lapcraft_domain::protocol::decrypt(&packet(Gt7PacketFormat::A, 2, 0x1234_5678, 1.0, 0, 1))
            .is_none()
    );
}

#[test]
fn packet_c_decrypts_with_beef_constant() {
    let encrypted = packet(Gt7PacketFormat::C, 3, MAGIC, 10.0, 0, 1);
    let plain = lapcraft_domain::protocol::decrypt(&encrypted).expect("decrypt");
    assert_eq!(i16::from_le_bytes(plain[0x74..0x76].try_into().unwrap()), 3);
}

#[test]
fn parses_documented_offsets() {
    let mut packet = vec![0u8; 296];
    packet[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    packet[0x04..0x08].copy_from_slice(&1.5f32.to_le_bytes());
    packet[0x08..0x0C].copy_from_slice(&2.5f32.to_le_bytes());
    packet[0x0C..0x10].copy_from_slice(&3.5f32.to_le_bytes());
    packet[0x3C..0x40].copy_from_slice(&7000f32.to_le_bytes());
    packet[0x44..0x48].copy_from_slice(&45.5f32.to_le_bytes());
    packet[0x4C..0x50].copy_from_slice(&42.5f32.to_le_bytes());
    packet[0x60..0x64].copy_from_slice(&80f32.to_le_bytes());
    packet[0x64..0x68].copy_from_slice(&81f32.to_le_bytes());
    packet[0x68..0x6C].copy_from_slice(&82f32.to_le_bytes());
    packet[0x6C..0x70].copy_from_slice(&83f32.to_le_bytes());
    packet[0x70..0x74].copy_from_slice(&99i32.to_le_bytes());
    packet[0x74..0x76].copy_from_slice(&3i16.to_le_bytes());
    packet[0x78..0x7C].copy_from_slice(&88_000i32.to_le_bytes());
    packet[0x7C..0x80].copy_from_slice(&90_000i32.to_le_bytes());
    packet[0x8E..0x90].copy_from_slice(&1i16.to_le_bytes());
    packet[0x90] = 4;
    packet[0x91] = 200;
    packet[0x92] = 10;
    packet[0x124..0x128].copy_from_slice(&3474i32.to_le_bytes());

    let sample = PacketAParser::parse(&packet, 1234);
    assert_eq!(sample.speed_mps, 42.5);
    assert_eq!(sample.position_x, 1.5);
    assert_eq!(sample.position_y, 2.5);
    assert_eq!(sample.position_z, 3.5);
    assert_eq!(sample.rpm, 7000.0);
    assert_eq!(sample.fuel, 45.5);
    assert_eq!(sample.tyre_temp_fl, 80.0);
    assert_eq!(sample.tyre_temp_rr, 83.0);
    assert_eq!(sample.packet_id, 99);
    assert_eq!(sample.lap_count, 3);
    assert_eq!(sample.best_lap_time_ms, 88_000);
    assert_eq!(sample.last_lap_time_ms, 90_000);
    assert_eq!(sample.flags & 1, 1);
    assert_eq!(sample.gear, 4);
    assert_eq!(sample.throttle, 200);
    assert_eq!(sample.brake, 10);
    assert_eq!(sample.car_code, 3474);
    assert_eq!(sample.time_nanos, 1234);
}

#[test]
fn parses_steering_only_for_wider_packets() {
    for format in [
        Gt7PacketFormat::B,
        Gt7PacketFormat::Tilde,
        Gt7PacketFormat::C,
    ] {
        let mut packet = vec![0u8; format.size()];
        packet[0x128..0x12C].copy_from_slice(&(std::f32::consts::PI / 2.0).to_le_bytes());
        assert!((PacketAParser::parse(&packet, 0).steering.unwrap() - 0.5).abs() < 0.0001);
    }
    let mut over = vec![0u8; Gt7PacketFormat::C.size()];
    over[0x128..0x12C].copy_from_slice(&(std::f32::consts::PI * 2.0).to_le_bytes());
    assert_eq!(PacketAParser::parse(&over, 0).steering, Some(1.0));
    let mut broken = vec![0u8; Gt7PacketFormat::C.size()];
    broken[0x128..0x12C].copy_from_slice(&f32::NAN.to_le_bytes());
    assert_eq!(PacketAParser::parse(&broken, 0).steering, None);
    assert_eq!(PacketAParser::parse(&vec![0u8; 296], 0).steering, None);
}

#[test]
fn decoder_rejects_unsupported_size_and_decodes_fixture() {
    let decoder = Gt7Decoder;
    assert!(matches!(
        decoder.decode(&[0u8; 4], 0),
        DecodeResult::Invalid(reason) if reason == "unsupported-size:4"
    ));

    let fixture: serde_json::Value = serde_json::from_slice(
        &lapcraft_conformance::fixture_bytes("protocol/packet-a-basic").unwrap(),
    )
    .unwrap();
    let raw = fixture["datagram_hex"].as_str().unwrap();
    let datagram: Vec<u8> = (0..raw.len())
        .step_by(2)
        .map(|index| u8::from_str_radix(&raw[index..index + 2], 16).unwrap())
        .collect();
    let received_at: i64 = fixture["received_at_nanos"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let expected = &fixture["expected"];
    let DecodeResult::Success(sample) = decoder.decode(&datagram, received_at) else {
        panic!("fixture should decode");
    };
    assert_eq!(
        sample.speed_mps.to_bits(),
        u32::from_str_radix(expected["speed_mps_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.throttle,
        expected["throttle"].as_i64().unwrap() as i32
    );
    assert_eq!(sample.brake, expected["brake"].as_i64().unwrap() as i32);
    assert_eq!(sample.gear, expected["gear"].as_i64().unwrap() as i32);
    assert_eq!(
        sample.rpm.to_bits(),
        u32::from_str_radix(expected["rpm_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.position_x.to_bits(),
        u32::from_str_radix(expected["position_x_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.position_y.to_bits(),
        u32::from_str_radix(expected["position_y_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.position_z.to_bits(),
        u32::from_str_radix(expected["position_z_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.lap_count,
        expected["lap_count"].as_i64().unwrap() as i32
    );
    assert_eq!(
        sample.best_lap_time_ms,
        expected["best_lap_time_ms"].as_i64().unwrap() as i32
    );
    assert_eq!(
        sample.last_lap_time_ms,
        expected["last_lap_time_ms"].as_i64().unwrap() as i32
    );
    assert_eq!(sample.flags, expected["flags"].as_i64().unwrap() as i32);
    assert_eq!(
        sample.car_code,
        expected["car_code"].as_i64().unwrap() as i32
    );
    assert_eq!(
        sample.fuel.to_bits(),
        u32::from_str_radix(expected["fuel_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.tyre_temp_fl.to_bits(),
        u32::from_str_radix(expected["tyre_temp_fl_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.tyre_temp_fr.to_bits(),
        u32::from_str_radix(expected["tyre_temp_fr_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.tyre_temp_rl.to_bits(),
        u32::from_str_radix(expected["tyre_temp_rl_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.tyre_temp_rr.to_bits(),
        u32::from_str_radix(expected["tyre_temp_rr_bits"].as_str().unwrap(), 16).unwrap()
    );
    assert_eq!(
        sample.packet_id,
        expected["packet_id"].as_i64().unwrap() as i32
    );
    assert!(!expected["steering_present"].as_bool().unwrap());
    assert_eq!(sample.steering, None);
    assert_eq!(sample.time_nanos, received_at);
    assert_eq!(sample.current_lap_time_ms, 0);
}

#[test]
fn normalize_ipv4_matches_android_rules() {
    assert_eq!(lapcraft_domain::normalize_ipv4(" 192.168.001.5 "), None);
    assert_eq!(
        lapcraft_domain::normalize_ipv4("192.168.1.5"),
        Some("192.168.1.5".to_owned())
    );
    assert_eq!(lapcraft_domain::normalize_ipv4("256.1.1.1"), None);
    assert_eq!(lapcraft_domain::normalize_ipv4("1.2.3"), None);
    assert_eq!(lapcraft_domain::normalize_ipv4("1.2.3.4.5"), None);
}

#[allow(dead_code)]
fn _sample_shape(sample: Sample) -> f32 {
    sample.speed_mps
}
