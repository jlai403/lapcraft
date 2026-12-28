use std::sync::OnceLock;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct SampleOut {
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
    pub has_steering: i32,
    pub steering: f32,
    pub current_lap_time_ms: i32,
}

unsafe extern "C" {
    fn lc_tel_abi_version() -> u64;
    fn lc_tel_salsa_xor(
        key: *const u8,
        key_len: usize,
        nonce: *const u8,
        nonce_len: usize,
        input: *const u8,
        input_len: usize,
        out: *mut u8,
        out_len: usize,
    ) -> i64;
    fn lc_tel_decrypt(
        datagram: *const u8,
        datagram_len: usize,
        out: *mut u8,
        out_len: usize,
    ) -> i64;
    fn lc_tel_decode_sample(
        datagram: *const u8,
        datagram_len: usize,
        received_at_nanos: i64,
        out: *mut SampleOut,
        reason: *mut u8,
        reason_len: usize,
    ) -> i32;
    fn lc_tel_parse(
        decrypted: *const u8,
        decrypted_len: usize,
        received_at_nanos: i64,
        out: *mut SampleOut,
    ) -> i32;
}

fn check_abi() {
    static ABI: OnceLock<()> = OnceLock::new();
    ABI.get_or_init(|| {
        let version = unsafe { lc_tel_abi_version() };
        assert_eq!(
            version, 1,
            "blood telemetry ABI version mismatch: {version}"
        );
    });
}

pub fn apply_xor(key: &[u8; 32], nonce: &[u8; 8], input: &[u8]) -> Vec<u8> {
    check_abi();
    let mut out = vec![0u8; input.len()];
    let written = unsafe {
        lc_tel_salsa_xor(
            key.as_ptr(),
            key.len(),
            nonce.as_ptr(),
            nonce.len(),
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            out.len(),
        )
    };
    assert_eq!(
        written,
        input.len() as i64,
        "blood salsa20 failed for length {}",
        input.len()
    );
    out
}

pub fn decrypt(datagram: &[u8]) -> Option<Vec<u8>> {
    check_abi();
    let mut out = vec![0u8; datagram.len()];
    let written = unsafe {
        lc_tel_decrypt(
            datagram.as_ptr(),
            datagram.len(),
            out.as_mut_ptr(),
            out.len(),
        )
    };
    if written < 0 {
        panic!("blood decrypt buffer too small");
    }
    if written == 0 {
        return None;
    }
    out.truncate(written as usize);
    Some(out)
}

pub fn decode(datagram: &[u8], received_at_nanos: i64) -> Result<SampleOut, String> {
    check_abi();
    let mut out = SampleOut::default();
    let mut reason = [0u8; 64];
    let status = unsafe {
        lc_tel_decode_sample(
            datagram.as_ptr(),
            datagram.len(),
            received_at_nanos,
            &mut out,
            reason.as_mut_ptr(),
            reason.len(),
        )
    };
    if status == 1 {
        return Ok(out);
    }
    if status == 2 {
        let end = reason
            .iter()
            .position(|byte| *byte == 0)
            .unwrap_or(reason.len());
        return Err(String::from_utf8_lossy(&reason[..end]).into_owned());
    }
    panic!("blood decode failed with status {status}");
}

pub fn parse(decrypted: &[u8], received_at_nanos: i64) -> Option<SampleOut> {
    check_abi();
    let mut out = SampleOut::default();
    let status = unsafe {
        lc_tel_parse(
            decrypted.as_ptr(),
            decrypted.len(),
            received_at_nanos,
            &mut out,
        )
    };
    if status == 1 {
        Some(out)
    } else if status == 2 {
        None
    } else {
        panic!("blood parse failed with status {status}");
    }
}
