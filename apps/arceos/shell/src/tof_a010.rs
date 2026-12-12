//! Incremental parser for the MaixSense A010 UART depth-frame protocol.

use std::vec::Vec;

/// Fixed frame-header size documented by the A010 UART output format.
pub const HEADER_LEN: usize = 16;
/// Frame prefix bytes.
pub const SYNC0: u8 = 0x00;
pub const SYNC1: u8 = 0xff;
/// Frame suffix byte.
pub const TAIL: u8 = 0xdd;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameSize {
    /// `AT+BINN=1`: 100x100 output.
    Binn1,
    /// `AT+BINN=2`: 50x50 output.
    Binn2,
    /// `AT+BINN=4`: 25x25 output.
    Binn4,
}

impl FrameSize {
    pub const fn dimensions(self) -> (usize, usize) {
        match self {
            Self::Binn1 => (100, 100),
            Self::Binn2 => (50, 50),
            Self::Binn4 => (25, 25),
        }
    }

    fn matches_length(self, length: u16) -> bool {
        let (rows, cols) = self.dimensions();
        let pixels = (rows * cols) as u16;
        // Official host code treats `dataLen` as fixed metadata + pixels.
        // Checksum and tail are two additional bytes outside `dataLen`.
        length == (HEADER_LEN as u16) + pixels
    }
}

/// A complete depth frame returned by [`A010Parser`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Frame {
    pub rows: usize,
    pub cols: usize,
    pub frame_id: u16,
    pub metadata_ok: bool,
    pub header: [u8; HEADER_LEN],
    pub pixels: Vec<u8>,
    pub checksum: u8,
    pub checksum_ok: bool,
    pub raw_length: u16,
}

#[derive(Debug)]
enum State {
    Sync0,
    Sync1,
    LenLo,
    LenHi {
        lo: u8,
    },
    Header {
        size: FrameSize,
        raw_length: u16,
        header: [u8; HEADER_LEN],
        pos: usize,
    },
    Pixels {
        size: FrameSize,
        raw_length: u16,
        header: [u8; HEADER_LEN],
        pos: usize,
        pixels: Vec<u8>,
    },
    Checksum {
        size: FrameSize,
        raw_length: u16,
        header: [u8; HEADER_LEN],
        pixels: Vec<u8>,
    },
    Tail {
        size: FrameSize,
        raw_length: u16,
        header: [u8; HEADER_LEN],
        pixels: Vec<u8>,
        checksum: u8,
        checksum_ok: bool,
        metadata_ok: bool,
    },
}

/// Incrementally consumes arbitrary UART chunks and emits complete frames.
pub struct A010Parser {
    state: State,
    expected: Option<FrameSize>,
    pub bad_frames: u64,
    pub resyncs: u64,
}

impl A010Parser {
    pub fn new(expected: Option<FrameSize>) -> Self {
        Self {
            state: State::Sync0,
            expected,
            bad_frames: 0,
            resyncs: 0,
        }
    }

    /// Feeds one UART chunk and returns every complete frame it contains.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Frame> {
        let mut frames = Vec::new();
        for &byte in bytes {
            if let Some(frame) = self.push_byte(byte) {
                frames.push(frame);
            }
        }
        frames
    }

    fn push_byte(&mut self, byte: u8) -> Option<Frame> {
        let state = core::mem::replace(&mut self.state, State::Sync0);
        match state {
            State::Sync0 => {
                if byte == SYNC0 {
                    self.state = State::Sync1;
                }
                None
            }
            State::Sync1 => {
                if byte == SYNC1 {
                    self.state = State::LenLo;
                } else {
                    self.resyncs += 1;
                    if byte == SYNC0 {
                        self.state = State::Sync1;
                    }
                }
                None
            }
            State::LenLo => {
                self.state = State::LenHi { lo: byte };
                None
            }
            State::LenHi { lo } => {
                let raw_length = u16::from_le_bytes([lo, byte]);
                let size = match self.expected {
                    Some(size) if size.matches_length(raw_length) => Some(size),
                    Some(_) => None,
                    None => [FrameSize::Binn4, FrameSize::Binn2, FrameSize::Binn1]
                        .into_iter()
                        .find(|size| size.matches_length(raw_length)),
                };
                match size {
                    Some(size) => {
                        self.state = State::Header {
                            size,
                            raw_length,
                            header: [0; HEADER_LEN],
                            pos: 0,
                        };
                    }
                    None => {
                        self.bad_frames += 1;
                        self.resyncs += 1;
                    }
                }
                None
            }
            State::Header {
                size,
                raw_length,
                mut header,
                pos,
            } => {
                header[pos] = byte;
                let next = pos + 1;
                if next == HEADER_LEN {
                    let (rows, cols) = size.dimensions();
                    self.state = State::Pixels {
                        size,
                        raw_length,
                        header,
                        pos: 0,
                        pixels: Vec::with_capacity(rows * cols),
                    };
                } else {
                    self.state = State::Header {
                        size,
                        raw_length,
                        header,
                        pos: next,
                    };
                }
                None
            }
            State::Pixels {
                size,
                raw_length,
                header,
                pos,
                mut pixels,
            } => {
                pixels.push(byte);
                let (rows, cols) = size.dimensions();
                if pixels.len() == rows * cols {
                    self.state = State::Checksum {
                        size,
                        raw_length,
                        header,
                        pixels,
                    };
                } else {
                    self.state = State::Pixels {
                        size,
                        raw_length,
                        header,
                        pos: pos + 1,
                        pixels,
                    };
                }
                None
            }
            State::Checksum {
                size,
                raw_length,
                header,
                pixels,
            } => {
                let (rows, cols) = size.dimensions();
                let metadata_ok = header[0] == 0xff
                    && header[9] == 0x00
                    && (header[10] == 0 || usize::from(header[10]) == rows)
                    && (header[11] == 0 || usize::from(header[11]) == cols)
                    && header[15] == 0xff;
                let checksum_ok = byte == checksum8(raw_length, &header, &pixels);
                if !checksum_ok || !metadata_ok {
                    self.bad_frames += 1;
                }
                self.state = State::Tail {
                    size,
                    raw_length,
                    header,
                    pixels,
                    checksum: byte,
                    checksum_ok,
                    metadata_ok,
                };
                None
            }
            State::Tail {
                size,
                raw_length,
                header,
                pixels,
                checksum,
                checksum_ok,
                metadata_ok,
            } => {
                if byte != TAIL {
                    self.bad_frames += 1;
                    self.resyncs += 1;
                    return None;
                }
                let (rows, cols) = size.dimensions();
                Some(Frame {
                    rows,
                    cols,
                    frame_id: u16::from_le_bytes([header[12], header[13]]) & 0x0fff,
                    metadata_ok,
                    header,
                    pixels,
                    checksum,
                    checksum_ok,
                    raw_length,
                })
            }
        }
    }
}

fn checksum8(raw_length: u16, header: &[u8; HEADER_LEN], pixels: &[u8]) -> u8 {
    let mut sum = SYNC0.wrapping_add(SYNC1);
    sum = sum.wrapping_add(raw_length as u8);
    sum = sum.wrapping_add((raw_length >> 8) as u8);
    for &byte in header {
        sum = sum.wrapping_add(byte);
    }
    for &byte in pixels {
        sum = sum.wrapping_add(byte);
    }
    sum
}

/// Converts an 8-bit depth sample to an RGB565 heat-map color.
pub const fn depth_color(value: u8) -> u16 {
    DEPTH_LUT[value as usize]
}

const fn build_depth_lut() -> [u16; 256] {
    let mut lut = [rgb565(0x111827); 256];
    let mut i = 1usize;
    while i < 256 {
        let value = i as u32;
        let (r, g, b) = if value < 43 {
            (255, value * 255 / 42, 0)
        } else if value < 85 {
            (255 - (value - 43) * 255 / 42, 255, 0)
        } else if value < 128 {
            (0, 255, (value - 85) * 255 / 43)
        } else if value < 170 {
            (0, 255 - (value - 128) * 255 / 42, 255)
        } else if value < 213 {
            ((value - 170) * 255 / 43, 0, 255)
        } else {
            (255, 0, 255 - (value - 213) * 255 / 42)
        };
        lut[i] = rgb565((r << 16) | (g << 8) | b);
        i += 1;
    }
    lut
}

const fn rgb565(rgb: u32) -> u16 {
    let r = ((rgb >> 16) & 0xff) as u16;
    let g = ((rgb >> 8) & 0xff) as u16;
    let b = (rgb & 0xff) as u16;
    ((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)
}

const DEPTH_LUT: [u16; 256] = build_depth_lut();

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_frame(size: FrameSize, bad_checksum: bool) -> Vec<u8> {
        let (rows, cols) = size.dimensions();
        let pixels: Vec<u8> = (0..rows * cols).map(|i| (i % 251) as u8).collect();
        let mut header = [0u8; HEADER_LEN];
        header[0] = 0xff;
        header[9] = 0x00;
        header[10] = rows as u8;
        header[11] = cols as u8;
        header[12..14].copy_from_slice(&0x1234u16.to_le_bytes());
        header[15] = 0xff;
        let body_len = (HEADER_LEN + pixels.len()) as u16;
        let checksum = if bad_checksum {
            checksum8(body_len, &header, &pixels).wrapping_add(1)
        } else {
            checksum8(body_len, &header, &pixels)
        };
        let mut bytes = vec![SYNC0, SYNC1];
        bytes.extend_from_slice(&body_len.to_le_bytes());
        bytes.extend_from_slice(&header);
        bytes.extend_from_slice(&pixels);
        bytes.push(checksum);
        bytes.push(TAIL);
        bytes
    }

    #[test]
    fn parses_fragmented_supported_frames() {
        let bytes = sample_frame(FrameSize::Binn4, false);
        let mut parser = A010Parser::new(None);
        let mut frames = Vec::new();
        for chunk in bytes.chunks(3) {
            frames.extend(parser.push(chunk));
        }
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].rows, frames[0].cols), (25, 25));
        assert_eq!(frames[0].frame_id, 0x0234);
        assert!(frames[0].metadata_ok);
        assert!(frames[0].checksum_ok);
    }

    #[test]
    fn resyncs_after_bad_checksum_and_bad_tail() {
        let mut bytes = sample_frame(FrameSize::Binn4, true);
        bytes.push(0x00);
        bytes.extend_from_slice(&sample_frame(FrameSize::Binn4, false));
        let mut parser = A010Parser::new(Some(FrameSize::Binn4));
        let frames = parser.push(&bytes);
        assert_eq!(frames.len(), 2);
        assert!(!frames[0].checksum_ok);
        assert!(frames[1].checksum_ok);
        assert!(parser.bad_frames >= 1);
    }

    #[test]
    fn rejects_unsupported_length_and_recovers() {
        let mut bytes = vec![SYNC0, SYNC1, 0x03, 0x00, 0xdd];
        bytes.extend_from_slice(&sample_frame(FrameSize::Binn2, false));
        let mut parser = A010Parser::new(None);
        let frames = parser.push(&bytes);
        assert_eq!(frames.len(), 1);
        assert_eq!((frames[0].rows, frames[0].cols), (50, 50));
        assert!(parser.bad_frames >= 1);
    }
}
