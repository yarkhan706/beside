//! Wire format of the scrcpy 5.2 server: video/audio packet headers, control and device messages.

use std::io::{self, Read};

pub const KEY_BACK: u32 = 4;
pub const KEY_PASTE: u32 = 279;
pub const META_SHIFT: u32 = 0x1;
pub const META_CTRL: u32 = 0x1000;

const TYPE_INJECT_KEYCODE: u8 = 0;
const TYPE_INJECT_TEXT: u8 = 1;
const TYPE_INJECT_TOUCH: u8 = 2;
const TYPE_INJECT_SCROLL: u8 = 3;
const TYPE_GET_CLIPBOARD: u8 = 8;
const TYPE_SET_CLIPBOARD: u8 = 9;
const TYPE_START_APP: u8 = 16;
const TYPE_SCAN_FILE: u8 = 22;

const DEVICE_CLIPBOARD: u8 = 0;
const DEVICE_ACK_CLIPBOARD: u8 = 1;
const DEVICE_UHID_OUTPUT: u8 = 2;

const COPY_KEY_COPY: u8 = 1;
const POINTER_ID_FINGER: i64 = -2;
const FULL_PRESSURE: u16 = 0xffff;
const SCROLL_RANGE: f32 = 16.0;
const MAX_INJECTED_TEXT_BYTES: usize = 300;
const MAX_CLIPBOARD_BYTES: usize = (1 << 18) - 14;

const FLAG_SESSION: u64 = 1 << 63;
const FLAG_CONFIG: u64 = 1 << 62;
const MAX_PACKET_BYTES: usize = 32 << 20;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

/// A point in video pixels, together with the video size it refers to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub screen: Size,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TouchAction {
    Down = 0,
    Up = 1,
    Move = 2,
}

#[derive(Debug, PartialEq)]
pub enum Packet {
    /// The video restarts with this size.
    Session(Size),
    /// Codec setup data that must precede the next media packet.
    Config(Vec<u8>),
    Media(Vec<u8>),
}

#[derive(Debug, PartialEq)]
pub enum DeviceMessage {
    Clipboard(String),
    Ignored,
}

pub fn key_press(keycode: u32, meta: u32) -> Vec<u8> {
    let mut message = Vec::with_capacity(28);
    for action in [0u8, 1] {
        message.extend([TYPE_INJECT_KEYCODE, action]);
        message.extend(keycode.to_be_bytes());
        message.extend(0u32.to_be_bytes());
        message.extend(meta.to_be_bytes());
    }
    message
}

pub fn text(text: &str) -> Vec<u8> {
    let bytes = truncate_utf8(text, MAX_INJECTED_TEXT_BYTES);
    let mut message = vec![TYPE_INJECT_TEXT];
    push_with_length(&mut message, bytes);
    message
}

pub fn touch(action: TouchAction, position: Position) -> Vec<u8> {
    let pressure = if action == TouchAction::Up { 0 } else { FULL_PRESSURE };
    let mut message = vec![TYPE_INJECT_TOUCH, action as u8];
    message.extend(POINTER_ID_FINGER.to_be_bytes());
    push_position(&mut message, position);
    message.extend(pressure.to_be_bytes());
    message.extend(0u32.to_be_bytes());
    message.extend(0u32.to_be_bytes());
    message
}

pub fn scroll(position: Position, horizontal: f32, vertical: f32) -> Vec<u8> {
    let mut message = vec![TYPE_INJECT_SCROLL];
    push_position(&mut message, position);
    message.extend(scroll_fixed_point(horizontal).to_be_bytes());
    message.extend(scroll_fixed_point(vertical).to_be_bytes());
    message.extend(0u32.to_be_bytes());
    message
}

pub fn copy_from_phone() -> Vec<u8> {
    vec![TYPE_GET_CLIPBOARD, COPY_KEY_COPY]
}

pub fn set_clipboard(text: &str, paste: bool) -> Vec<u8> {
    let bytes = truncate_utf8(text, MAX_CLIPBOARD_BYTES);
    let mut message = vec![TYPE_SET_CLIPBOARD];
    message.extend(0u64.to_be_bytes());
    message.push(paste as u8);
    push_with_length(&mut message, bytes);
    message
}

pub fn start_app(package: &str) -> Vec<u8> {
    let bytes = truncate_utf8(package, u8::MAX as usize);
    let mut message = vec![TYPE_START_APP, bytes.len() as u8];
    message.extend(bytes);
    message
}

/// Makes a new file show up in the phone's gallery and file apps.
pub fn scan_file(path: &str) -> Vec<u8> {
    let mut message = vec![TYPE_SCAN_FILE];
    push_with_length(&mut message, path.as_bytes());
    message
}

pub fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_be_bytes(bytes))
}

pub fn read_packet(reader: &mut impl Read) -> io::Result<Packet> {
    let mut header = [0; 12];
    reader.read_exact(&mut header)?;
    let flags = u64::from_be_bytes(header[..8].try_into().unwrap());
    let last_word = u32::from_be_bytes(header[8..].try_into().unwrap());
    if flags & FLAG_SESSION != 0 {
        return Ok(Packet::Session(Size { width: flags as u32, height: last_word }));
    }
    let payload = read_payload(reader, last_word as usize)?;
    Ok(if flags & FLAG_CONFIG != 0 { Packet::Config(payload) } else { Packet::Media(payload) })
}

pub fn read_device_message(reader: &mut impl Read) -> io::Result<DeviceMessage> {
    let mut kind = [0; 1];
    reader.read_exact(&mut kind)?;
    match kind[0] {
        DEVICE_CLIPBOARD => {
            let length = read_u32(reader)? as usize;
            let payload = read_payload(reader, length)?;
            Ok(DeviceMessage::Clipboard(String::from_utf8_lossy(&payload).into_owned()))
        }
        DEVICE_ACK_CLIPBOARD => {
            reader.read_exact(&mut [0; 8])?;
            Ok(DeviceMessage::Ignored)
        }
        DEVICE_UHID_OUTPUT => {
            let mut header = [0; 4];
            reader.read_exact(&mut header)?;
            read_payload(reader, u16::from_be_bytes([header[2], header[3]]) as usize)?;
            Ok(DeviceMessage::Ignored)
        }
        other => Err(invalid_data(format!("unknown message type {other} from the phone"))),
    }
}

fn read_payload(reader: &mut impl Read, length: usize) -> io::Result<Vec<u8>> {
    if length > MAX_PACKET_BYTES {
        return Err(invalid_data(format!("packet of {length} bytes is too large")));
    }
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload)?;
    Ok(payload)
}

fn invalid_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn push_position(message: &mut Vec<u8>, position: Position) {
    message.extend(position.x.to_be_bytes());
    message.extend(position.y.to_be_bytes());
    message.extend((position.screen.width as u16).to_be_bytes());
    message.extend((position.screen.height as u16).to_be_bytes());
}

fn push_with_length(message: &mut Vec<u8>, bytes: &[u8]) {
    message.extend((bytes.len() as u32).to_be_bytes());
    message.extend(bytes);
}

fn scroll_fixed_point(amount: f32) -> i16 {
    ((amount / SCROLL_RANGE).clamp(-1.0, 1.0) * i16::MAX as f32) as i16
}

fn truncate_utf8(text: &str, max_bytes: usize) -> &[u8] {
    let mut end = text.len().min(max_bytes);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text.as_bytes()[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Size = Size { width: 720, height: 1600 };

    #[test]
    fn touch_has_the_layout_the_server_reads() {
        let message = touch(TouchAction::Down, Position { x: 10, y: 20, screen: SCREEN });
        let mut expected = vec![2, 0];
        expected.extend((-2i64).to_be_bytes());
        expected.extend([0, 0, 0, 10, 0, 0, 0, 20, 0x02, 0xd0, 0x06, 0x40, 0xff, 0xff]);
        expected.extend([0; 8]);
        assert_eq!(message, expected);
    }

    #[test]
    fn lifting_a_finger_has_no_pressure() {
        let message = touch(TouchAction::Up, Position { x: 0, y: 0, screen: SCREEN });
        assert_eq!(message[22..24], [0, 0]);
    }

    #[test]
    fn key_press_is_down_then_up() {
        let message = key_press(KEY_BACK, 0);
        assert_eq!(message.len(), 28);
        assert_eq!((message[1], message[15]), (0, 1));
    }

    #[test]
    fn session_packet_carries_the_video_size() {
        let bytes = [0x80, 0, 0, 0, 0, 0, 0x02, 0xd0, 0, 0, 0x06, 0x40];
        assert_eq!(read_packet(&mut &bytes[..]).unwrap(), Packet::Session(SCREEN));
    }

    #[test]
    fn config_and_media_packets_are_told_apart() {
        let config = [0x40, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 7, 8];
        let key_frame = [0x20, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0, 1, 9];
        assert_eq!(read_packet(&mut &config[..]).unwrap(), Packet::Config(vec![7, 8]));
        assert_eq!(read_packet(&mut &key_frame[..]).unwrap(), Packet::Media(vec![9]));
    }

    #[test]
    fn oversized_packet_is_rejected() {
        let bytes = [0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff];
        assert!(read_packet(&mut &bytes[..]).is_err());
    }

    #[test]
    fn clipboard_message_is_read() {
        let bytes = [0, 0, 0, 0, 2, b'h', b'i'];
        assert_eq!(read_device_message(&mut &bytes[..]).unwrap(), DeviceMessage::Clipboard("hi".into()));
    }

    #[test]
    fn long_text_is_cut_between_characters() {
        let message = text(&"é".repeat(200));
        assert!(std::str::from_utf8(&message[5..]).is_ok());
        assert_eq!(message.len(), 5 + 300);
    }

    #[test]
    fn scroll_is_clamped() {
        assert_eq!(scroll_fixed_point(100.0), i16::MAX);
        assert_eq!(scroll_fixed_point(0.0), 0);
    }
}
