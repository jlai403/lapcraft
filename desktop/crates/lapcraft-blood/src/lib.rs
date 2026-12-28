#![cfg(all(target_os = "linux", target_arch = "x86_64"))]

use std::sync::OnceLock;

pub mod hud;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LapBoundaryOut {
    pub lap_number: i32,
    pub start_nanos: i64,
    pub end_nanos: i64,
    pub lap_time_ms: i32,
    pub source: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DatagramOut {
    pub sample: SampleOut,
    pub has_boundary: i32,
    pub boundary: LapBoundaryOut,
    pub reason: [u8; 64],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptureOut {
    pub lap_time_ms: i32,
    pub sample_count: u64,
    pub reason: [u8; 64],
}

impl Default for DatagramOut {
    fn default() -> Self {
        Self {
            sample: SampleOut::default(),
            has_boundary: 0,
            boundary: LapBoundaryOut::default(),
            reason: [0u8; 64],
        }
    }
}

impl Default for CaptureOut {
    fn default() -> Self {
        Self {
            lap_time_ms: 0,
            sample_count: 0,
            reason: [0u8; 64],
        }
    }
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
    fn lc_tel_new() -> u64;
    fn lc_tel_free(handle: u64) -> i32;
    fn lc_tel_request_capture(handle: u64, expected_start_nanos: i64) -> i32;
    fn lc_tel_cancel_capture(handle: u64) -> i32;
    fn lc_tel_disconnect(handle: u64) -> i32;
    fn lc_tel_datagram(
        handle: u64,
        bytes: *const u8,
        bytes_len: usize,
        received_at_nanos: i64,
        out: *mut DatagramOut,
    ) -> i32;
    fn lc_tel_detector_on_sample(
        handle: u64,
        sample: *const SampleOut,
        out: *mut DatagramOut,
    ) -> i32;
    fn lc_tel_buffer_add(handle: u64, sample: *const SampleOut) -> i32;
    fn lc_tel_buffer_clear(handle: u64) -> i32;
    fn lc_tel_buffer_trim_before(handle: u64, nanos: i64) -> i32;
    fn lc_tel_buffer_covers(handle: u64, boundary: *const LapBoundaryOut) -> i32;
    fn lc_tel_buffer_samples_for(
        handle: u64,
        boundary: *const LapBoundaryOut,
        pre_roll_nanos: i64,
        out: *mut SampleOut,
        out_len: usize,
    ) -> i64;
    fn lc_tel_handle_boundary(
        handle: u64,
        boundary: *const LapBoundaryOut,
        out: *mut CaptureOut,
    ) -> i32;
    fn lc_tel_copy_samples(handle: u64, out: *mut SampleOut, out_len: usize) -> i64;
    fn lc_tel_last_failure(handle: u64, out: *mut u8, out_len: usize) -> i64;
    fn lc_tel_pps(handle: u64, now_nanos: i64) -> u64;
    fn lc_tel_accepted(handle: u64) -> u64;
    fn lc_tel_decode_errors(handle: u64) -> u64;
    fn lc_tel_state(handle: u64) -> i32;
    fn lc_tel_current_lap(handle: u64) -> i32;
    fn lc_tel_current_lap_start(handle: u64) -> i64;
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodeOutcome {
    Success {
        sample: SampleOut,
        boundary: Option<LapBoundaryOut>,
    },
    Invalid(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum CaptureDecision {
    Keep,
    Save {
        lap_time_ms: i32,
        samples: Vec<SampleOut>,
    },
    Rejected(String),
}

pub struct Session {
    handle: u64,
}

impl Session {
    pub fn new() -> Self {
        check_abi();
        let handle = unsafe { lc_tel_new() };
        assert_ne!(handle, 0, "blood telemetry session allocation failed");
        Self { handle }
    }

    pub fn request_capture(&self, expected_start_nanos: i64) {
        let status = unsafe { lc_tel_request_capture(self.handle, expected_start_nanos) };
        assert_eq!(
            status, 1,
            "blood request capture failed with status {status}"
        );
    }

    pub fn cancel_capture(&self) {
        let status = unsafe { lc_tel_cancel_capture(self.handle) };
        assert_eq!(
            status, 1,
            "blood cancel capture failed with status {status}"
        );
    }

    pub fn disconnect(&self) {
        let status = unsafe { lc_tel_disconnect(self.handle) };
        assert_eq!(status, 1, "blood disconnect failed with status {status}");
    }

    pub fn datagram(&self, datagram: &[u8], received_at_nanos: i64) -> DecodeOutcome {
        let mut out = DatagramOut::default();
        let status = unsafe {
            lc_tel_datagram(
                self.handle,
                datagram.as_ptr(),
                datagram.len(),
                received_at_nanos,
                &mut out,
            )
        };
        match status {
            1 => DecodeOutcome::Success {
                sample: out.sample,
                boundary: if out.has_boundary != 0 {
                    Some(out.boundary)
                } else {
                    None
                },
            },
            2 => DecodeOutcome::Invalid(c_buffer(&out.reason)),
            other => panic!("blood datagram failed with status {other}"),
        }
    }

    pub fn detector_on_sample(&self, sample: &SampleOut) -> Option<LapBoundaryOut> {
        let mut out = DatagramOut::default();
        let status = unsafe { lc_tel_detector_on_sample(self.handle, sample, &mut out) };
        assert_eq!(status, 1, "blood detector failed with status {status}");
        if out.has_boundary != 0 {
            Some(out.boundary)
        } else {
            None
        }
    }

    pub fn buffer_add(&self, sample: &SampleOut) {
        let status = unsafe { lc_tel_buffer_add(self.handle, sample) };
        assert_eq!(status, 1, "blood buffer add failed with status {status}");
    }

    pub fn buffer_clear(&self) {
        let status = unsafe { lc_tel_buffer_clear(self.handle) };
        assert_eq!(status, 1, "blood buffer clear failed with status {status}");
    }

    pub fn buffer_trim_before(&self, nanos: i64) {
        let status = unsafe { lc_tel_buffer_trim_before(self.handle, nanos) };
        assert_eq!(status, 1, "blood buffer trim failed with status {status}");
    }

    pub fn buffer_covers(&self, boundary: &LapBoundaryOut) -> bool {
        let result = unsafe { lc_tel_buffer_covers(self.handle, boundary) };
        assert!(
            result == 0 || result == 1,
            "blood buffer covers failed with {result}"
        );
        result == 1
    }

    pub fn buffer_samples_for(
        &self,
        boundary: &LapBoundaryOut,
        pre_roll_nanos: i64,
    ) -> Vec<SampleOut> {
        let count = unsafe {
            lc_tel_buffer_samples_for(
                self.handle,
                boundary,
                pre_roll_nanos,
                std::ptr::null_mut(),
                0,
            )
        };
        assert!(count >= 0, "blood buffer samples query failed with {count}");
        let mut samples = vec![SampleOut::default(); count as usize];
        if count > 0 {
            let copied = unsafe {
                lc_tel_buffer_samples_for(
                    self.handle,
                    boundary,
                    pre_roll_nanos,
                    samples.as_mut_ptr(),
                    samples.len(),
                )
            };
            assert_eq!(copied, count, "blood buffer samples copy mismatch");
        }
        samples
    }

    pub fn handle_boundary(&self, boundary: &LapBoundaryOut) -> CaptureDecision {
        let mut out = CaptureOut::default();
        let status = unsafe { lc_tel_handle_boundary(self.handle, boundary, &mut out) };
        match status {
            1 => CaptureDecision::Keep,
            2 => {
                let count = out.sample_count as usize;
                let mut samples = vec![SampleOut::default(); count];
                if count > 0 {
                    let copied = unsafe {
                        lc_tel_copy_samples(self.handle, samples.as_mut_ptr(), samples.len())
                    };
                    assert_eq!(copied, count as i64, "blood copy samples mismatch");
                }
                CaptureDecision::Save {
                    lap_time_ms: out.lap_time_ms,
                    samples,
                }
            }
            4 => CaptureDecision::Rejected(c_buffer(&out.reason)),
            other => panic!("blood handle boundary failed with status {other}"),
        }
    }

    pub fn last_failure(&self) -> Option<String> {
        let mut buffer = [0u8; 256];
        let written =
            unsafe { lc_tel_last_failure(self.handle, buffer.as_mut_ptr(), buffer.len()) };
        if written <= 0 {
            return None;
        }
        Some(c_buffer(&buffer))
    }

    pub fn pps(&self, now_nanos: i64) -> u64 {
        unsafe { lc_tel_pps(self.handle, now_nanos) }
    }

    pub fn accepted_packets(&self) -> u64 {
        unsafe { lc_tel_accepted(self.handle) }
    }

    pub fn decode_errors(&self) -> u64 {
        unsafe { lc_tel_decode_errors(self.handle) }
    }

    pub fn state(&self) -> i32 {
        unsafe { lc_tel_state(self.handle) }
    }

    pub fn current_lap(&self) -> i32 {
        unsafe { lc_tel_current_lap(self.handle) }
    }

    pub fn current_lap_start(&self) -> i64 {
        unsafe { lc_tel_current_lap_start(self.handle) }
    }
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            lc_tel_free(self.handle);
        }
    }
}

fn c_buffer(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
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
