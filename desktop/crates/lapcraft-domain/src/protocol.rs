use crate::model::Sample;
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
use crate::packet::PacketAParser;
#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
use crate::salsa20::apply_xor;

pub const KEY: &[u8; 32] = b"Simulator Interface Packet GT7 v";
pub const MAGIC: u32 = 0x4737_5330;
pub const PACKET_A_SIZE: usize = 296;
pub const HEARTBEAT: &[u8] = b"C";
pub const PACKET_SIZES: [usize; 4] = [296, 316, 344, 368];
pub const PORT_RECEIVE: u16 = 33740;
pub const PORT_SEND: u16 = 33739;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gt7PacketFormat {
    A,
    B,
    Tilde,
    C,
}

impl Gt7PacketFormat {
    pub const ALL: [Self; 4] = [Self::A, Self::B, Self::Tilde, Self::C];

    pub fn for_size(size: usize) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.size() == size)
    }

    pub fn size(self) -> usize {
        match self {
            Self::A => 296,
            Self::B => 316,
            Self::Tilde => 344,
            Self::C => 368,
        }
    }

    pub fn xor(self) -> u32 {
        match self {
            Self::A => 0xdead_beaf,
            Self::B | Self::C => 0xdead_beef,
            Self::Tilde => 0x55fa_bb4f,
        }
    }
}

pub struct Gt7Protocol;

impl Gt7Protocol {
    pub const KEY: &'static [u8; 32] = KEY;
    pub const MAGIC: u32 = MAGIC;
    pub const PACKET_A_SIZE: usize = PACKET_A_SIZE;
    pub const HEARTBEAT: &'static [u8] = HEARTBEAT;
    pub const PACKET_SIZES: [usize; 4] = PACKET_SIZES;
    pub const PORT_RECEIVE: u16 = PORT_RECEIVE;
    pub const PORT_SEND: u16 = PORT_SEND;
}

#[cfg(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
))]
pub fn decrypt(datagram: &[u8]) -> Option<Vec<u8>> {
    lapcraft_blood::decrypt(datagram)
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
pub fn decrypt(datagram: &[u8]) -> Option<Vec<u8>> {
    if datagram.len() < 68 {
        return None;
    }
    let preferred = Gt7PacketFormat::for_size(datagram.len());
    let mut candidates = Vec::with_capacity(4);
    if let Some(format) = preferred {
        candidates.push(format);
    }
    candidates.extend(
        Gt7PacketFormat::ALL
            .into_iter()
            .filter(|format| Some(*format) != preferred),
    );
    candidates
        .into_iter()
        .find_map(|format| decrypt_with(datagram, format.xor()))
}

#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "macos", target_arch = "aarch64")
)))]
fn decrypt_with(datagram: &[u8], xor: u32) -> Option<Vec<u8>> {
    let iv1 = u32::from_le_bytes(datagram[0x40..0x44].try_into().ok()?);
    let iv2 = iv1 ^ xor;
    let mut nonce = [0u8; 8];
    nonce[0..4].copy_from_slice(&iv2.to_le_bytes());
    nonce[4..8].copy_from_slice(&iv1.to_le_bytes());
    let decrypted = apply_xor(KEY, &nonce, datagram);
    if u32::from_le_bytes(decrypted[0..4].try_into().ok()?) == MAGIC {
        Some(decrypted)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodeResult {
    Success(Sample),
    Invalid(String),
}

pub trait TelemetryDecoder {
    fn decode(&self, datagram: &[u8], received_at_nanos: i64) -> DecodeResult;
}

#[derive(Default)]
pub struct Gt7Decoder;

impl TelemetryDecoder for Gt7Decoder {
    fn decode(&self, datagram: &[u8], received_at_nanos: i64) -> DecodeResult {
        if !PACKET_SIZES.contains(&datagram.len()) {
            return DecodeResult::Invalid(format!("unsupported-size:{}", datagram.len()));
        }
        #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
        {
            match lapcraft_blood::decode(datagram, received_at_nanos) {
                Ok(sample) => DecodeResult::Success(crate::model::sample_from_out(sample)),
                Err(reason) => DecodeResult::Invalid(reason),
            }
        }
        #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
        {
            let Some(decrypted) = decrypt(datagram) else {
                return DecodeResult::Invalid("decrypt-or-magic".to_owned());
            };
            DecodeResult::Success(PacketAParser::parse(&decrypted, received_at_nanos))
        }
    }
}

#[derive(Default)]
pub struct DecodeFailureLog {
    entries: Vec<String>,
    limit: usize,
}

impl DecodeFailureLog {
    pub fn new(limit: usize) -> Self {
        Self {
            entries: Vec::new(),
            limit,
        }
    }

    pub fn record(&mut self, size: usize, reason: &str) -> bool {
        let line = format!("{size} {reason}");
        if self.entries.contains(&line) || self.entries.len() >= self.limit {
            return false;
        }
        self.entries.push(line);
        true
    }
}
