//! Receives a file straight from the phone over Wi-Fi. DirectSender.java is the other side.

use crate::protocol::read_u32;
use anyhow::{bail, ensure, Context, Result};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;
use windows::Win32::Security::Cryptography::{
    BCryptDecrypt, BCryptDestroyKey, BCryptGenerateSymmetricKey, BCRYPT_AES_GCM_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
    BCRYPT_FLAGS, BCRYPT_KEY_HANDLE,
};

const SECRET_BYTES: usize = 32;
const TAG_BYTES: usize = 16;
const NONCE_BYTES: usize = 12;
const MAX_CHUNK_BYTES: usize = 1 << 20;
const CONNECT_TIME: Duration = Duration::from_secs(2);
const STALLED_TIME: Duration = Duration::from_secs(20);

pub struct DirectFile {
    socket: TcpStream,
    key: FileKey,
    next_chunk: u64,
    chunk: Vec<u8>,
}

impl DirectFile {
    /// Reads the port and secrets from the paired connection, then connects over Wi-Fi.
    pub fn open(paired: &mut impl Read, phone_address: &str) -> Result<Self> {
        let port = read_u32(paired)?;
        ensure!(port != 0, "the phone no longer has this file");
        let mut token = [0; SECRET_BYTES];
        let mut key = [0; SECRET_BYTES];
        paired.read_exact(&mut token)?;
        paired.read_exact(&mut key)?;
        let address = SocketAddr::new(phone_address.parse()?, port.try_into().context("unexpected port")?);
        let mut socket = TcpStream::connect_timeout(&address, CONNECT_TIME)?;
        socket.set_read_timeout(Some(STALLED_TIME))?;
        socket.write_all(&token)?;
        Ok(Self { socket, key: FileKey::new(&key)?, next_chunk: 0, chunk: Vec::new() })
    }

    /// Returns the next part of the file, or nothing once all of it has arrived.
    pub fn next(&mut self) -> Result<Option<&[u8]>> {
        let length = read_u32(&mut self.socket)? as usize;
        if !(TAG_BYTES..=MAX_CHUNK_BYTES).contains(&length) {
            bail!("unexpected chunk of {length} bytes");
        }
        self.chunk.resize(length, 0);
        self.socket.read_exact(&mut self.chunk)?;
        let content_length = length - TAG_BYTES;
        let (content, tag) = self.chunk.split_at_mut(content_length);
        self.key.open(self.next_chunk, content, tag)?;
        self.next_chunk += 1;
        Ok((content_length > 0).then_some(&self.chunk[..content_length]))
    }
}

/// An AES-256-GCM key from Windows' own cryptography.
struct FileKey(BCRYPT_KEY_HANDLE);

impl FileKey {
    fn new(secret: &[u8]) -> Result<Self> {
        let mut handle = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, None, secret, 0).ok()? };
        Ok(Self(handle))
    }

    /// Decrypts in place, and fails if anything was changed on the way.
    fn open(&self, number: u64, content: &mut [u8], tag: &mut [u8]) -> Result<()> {
        let mut nonce = [0; NONCE_BYTES];
        nonce[4..].copy_from_slice(&number.to_be_bytes());
        let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
            cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
            dwInfoVersion: 1,
            pbNonce: nonce.as_mut_ptr(),
            cbNonce: nonce.len() as u32,
            pbTag: tag.as_mut_ptr(),
            cbTag: tag.len() as u32,
            ..Default::default()
        };
        let mut written = 0;
        // SAFETY: BCrypt allows the input and output to be the same buffer, and `info` outlives the call.
        let status = unsafe {
            let input = std::slice::from_raw_parts(content.as_ptr(), content.len());
            BCryptDecrypt(self.0, Some(input), Some(&info as *const _ as *const _), None, Some(content), &mut written, BCRYPT_FLAGS(0))
        };
        status.ok().context("the file was damaged on the way")
    }
}

impl Drop for FileKey {
    fn drop(&mut self) {
        let _ = unsafe { BCryptDestroyKey(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Test case 14 of the AES-GCM specification.
    #[test]
    fn known_ciphertext_opens_and_changes_are_noticed() {
        let key = FileKey::new(&[0; SECRET_BYTES]).unwrap();
        let sealed = [0xce, 0xa7, 0x40, 0x3d, 0x4d, 0x60, 0x6b, 0x6e, 0x07, 0x4e, 0xc5, 0xd3, 0xba, 0xf3, 0x9d, 0x18];
        let tag = [0xd0, 0xd1, 0xc8, 0xa7, 0x99, 0x99, 0x6b, 0xf0, 0x26, 0x5b, 0x98, 0xb5, 0xd4, 0x8a, 0xb9, 0x19];
        let mut content = sealed;
        key.open(0, &mut content, &mut tag.clone()).unwrap();
        assert_eq!(content, [0; 16]);

        let mut changed = sealed;
        changed[0] ^= 1;
        assert!(key.open(0, &mut changed, &mut tag.clone()).is_err());
    }

    /// Run by phone/test-direct.ps1, which starts the phone's real sending code first.
    #[test]
    #[ignore]
    fn receives_from_the_phone_code() {
        let mut secrets = std::fs::File::open(std::env::var("BESIDE_SECRETS").unwrap()).unwrap();
        let expected = std::fs::read(std::env::var("BESIDE_FILE").unwrap()).unwrap();
        let started = std::time::Instant::now();
        let mut file = DirectFile::open(&mut secrets, "127.0.0.1").unwrap();
        let mut received = Vec::new();
        while let Some(part) = file.next().unwrap() {
            received.extend_from_slice(part);
        }
        let speed = received.len() as f64 / 1e6 / started.elapsed().as_secs_f64();
        assert!(received == expected);
        println!("{} bytes match, {speed:.0} MB/s", received.len());
    }
}
