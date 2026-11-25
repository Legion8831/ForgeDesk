use anyhow::{ensure, Result};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

pub fn is_gif(path: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("gif"))
}

pub struct Animation {
    bytes: Vec<u8>,
    index: usize,
    next: Instant,
}
impl Animation {
    const RECORD: usize = 5124;
    pub fn load(path: &str) -> Result<Self> {
        let output = Command::new("/usr/bin/python3")
            .args(["-I", "-c", include_str!("decode_gif.py"), path])
            .output()?;
        ensure!(
            output.status.success(),
            "GIF decode failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
        ensure!(
            !output.stdout.is_empty() && output.stdout.len() % Self::RECORD == 0,
            "Incomplete GIF frame"
        );
        Ok(Self {
            bytes: output.stdout,
            index: 0,
            next: Instant::now(),
        })
    }
    pub fn frame(&self) -> &[u8] {
        &self.bytes[self.index + 4..self.index + Self::RECORD]
    }
    pub fn schedule(&mut self) {
        let delay = u32::from_le_bytes(self.bytes[self.index..self.index + 4].try_into().unwrap());
        self.next = Instant::now() + Duration::from_millis(delay.into());
    }
    pub fn advance(&mut self) -> bool {
        if self.bytes.len() == Self::RECORD || Instant::now() < self.next {
            return false;
        }
        self.index = (self.index + Self::RECORD) % self.bytes.len();
        self.schedule();
        true
    }
}
