use anyhow::{bail, Context, Result};
use font8x8::UnicodeFonts;
use hidapi::{HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const VENDOR: u16 = 0x1038;
pub const APEX: u16 = 0x161c;
pub const ARCTIS: u16 = 0x12d7;
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DeviceStatus {
    pub apex: bool,
    pub arctis: bool,
    pub details: Vec<String>,
}
pub fn discover() -> Result<DeviceStatus> {
    let api = HidApi::new()?;
    let mut status = DeviceStatus::default();
    for d in api.device_list().filter(|d| d.vendor_id() == VENDOR) {
        status.apex |= d.product_id() == APEX;
        status.arctis |= d.product_id() == ARCTIS;
        status.details.push(format!(
            "{} 1038:{:04x} interface {} usage {:04x}:{:04x}",
            d.product_string().unwrap_or("SteelSeries"),
            d.product_id(),
            d.interface_number(),
            d.usage_page(),
            d.usage()
        ));
    }
    Ok(status)
}
fn open(pid: u16, interface: i32) -> Result<HidDevice> {
    let api = HidApi::new()?;
    let d=api.device_list().find(|d|d.vendor_id()==VENDOR && d.product_id()==pid && d.interface_number()==interface)
        .with_context(||format!("Device 1038:{pid:04x}, interface {interface}, not found. Use the 7X dongle in USB mode."))?;
    d.open_device(&api).context("Cannot open HID device. Install the supplied device permissions, then reconnect the device.")
}
fn feature(d: &HidDevice, p: &[u8]) -> Result<()> {
    d.send_feature_report(p)?;
    Ok(())
}
pub fn oled_packet(pixels: &[u8]) -> Result<Vec<u8>> {
    if pixels.len() != 128 * 40 {
        bail!("OLED image must contain exactly 128 × 40 pixels");
    }
    let mut p = vec![0; 642];
    p[0] = 0x61;
    for (i, &v) in pixels.iter().enumerate() {
        if v >= 128 {
            p[1 + i / 8] |= 1 << (7 - i % 8);
        }
    }
    Ok(p)
}
pub fn text_pixels(text: &str) -> Vec<u8> {
    let mut pixels = vec![0; 5120];
    for (row, line) in text.lines().take(4).enumerate() {
        for (col, ch) in line.chars().take(16).enumerate() {
            if let Some(glyph) = font8x8::BASIC_FONTS.get(ch) {
                for (y, bits) in glyph.iter().enumerate() {
                    for x in 0..8 {
                        if bits & (1 << x) != 0 {
                            pixels[(row * 10 + y) * 128 + col * 8 + x] = 255;
                        }
                    }
                }
            }
        }
    }
    pixels
}
pub fn image_pixels(path: &str) -> Result<Vec<u8>> {
    let img = image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()?;
    Ok(img
        .resize_exact(128, 40, image::imageops::FilterType::Triangle)
        .to_luma8()
        .into_raw())
}
pub fn local_clock_text() -> String {
    unsafe {
        let mut now: libc::time_t = 0;
        libc::time(&mut now);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return String::new();
        }
        let mut buf = [0u8; 64];
        let fmt = c"%H:%M:%S\n%a %d %b";
        let len = libc::strftime(
            buf.as_mut_ptr().cast::<libc::c_char>(),
            buf.len(),
            fmt.as_ptr(),
            &tm,
        );
        String::from_utf8_lossy(&buf[..len]).into_owned()
    }
}
const RGB_KEYS: [u8; 112] = {
    let mut keys = [0u8; 112];
    let mut idx = 0;
    let mut k = 4u8;
    while k <= 0x64 {
        keys[idx] = k;
        idx += 1;
        k += 1;
    }
    let mut k = 0x87u8;
    while k <= 0x8b {
        keys[idx] = k;
        idx += 1;
        k += 1;
    }
    let mut k = 0xe0u8;
    while k <= 0xe7 {
        keys[idx] = k;
        idx += 1;
        k += 1;
    }
    keys[idx] = 0xf0;
    keys[idx + 1] = 0xfb;
    keys
};
pub fn rgb_packet(color: [u8; 3], brightness: f32, overrides: &[(u8, [u8; 3])]) -> Vec<u8> {
    // USB HID keyboard usages. The Apex legacy report accepts usage/R/G/B tuples.
    let mut table = [None; 256];
    for &(id, c) in overrides {
        if table[id as usize].is_none() {
            table[id as usize] = Some(c);
        }
    }
    let scale = brightness.clamp(0., 1.);
    let mut p = vec![0; 643];
    p[1] = 0x3a;
    p[2] = RGB_KEYS.len() as u8;
    for (i, &k) in RGB_KEYS.iter().enumerate() {
        let c = table[k as usize].unwrap_or(color);
        p[3 + 4 * i] = k;
        for j in 0..3 {
            p[4 + 4 * i + j] = (c[j] as f32 * scale).round() as u8;
        }
    }
    p
}
pub struct RgbDevice(HidDevice);
impl RgbDevice {
    pub fn open() -> Result<Self> {
        Ok(Self(open(APEX, 1)?))
    }
    pub fn write(
        &self,
        color: [u8; 3],
        brightness: f32,
        overrides: &[(u8, [u8; 3])],
    ) -> Result<()> {
        feature(&self.0, &rgb_packet(color, brightness, overrides))
    }
    pub fn oled(&self, pixels: &[u8]) -> Result<()> {
        feature(&self.0, &oled_packet(pixels)?)
    }
}
pub fn onboard() -> Result<()> {
    let d = open(APEX, 1)?;
    let mut p = [0; 65];
    p[1] = 0x3b;
    let n = d.write(&p)?;
    if n != p.len() {
        bail!("Incomplete lighting restore");
    }
    Ok(())
}
fn headset_command(bytes: &[u8]) -> Result<()> {
    let d = open(ARCTIS, 3)?;
    let mut p = [0; 31];
    p[..bytes.len()].copy_from_slice(bytes);
    if d.write(&p)? != 31 {
        bail!("Incomplete headset command");
    }
    let mut save = [0; 31];
    save[0] = 6;
    save[1] = 9;
    if d.write(&save)? != 31 {
        bail!("Headset setting sent but save failed");
    }
    Ok(())
}
pub fn sidetone(level: u8) -> Result<()> {
    if level > 18 {
        bail!("Sidetone must be 0–18");
    }
    if level == 0 {
        headset_command(&[6, 0x35])
    } else {
        headset_command(&[6, 0x35, 1, 0, level])
    }
}
pub fn sleep(minutes: u8) -> Result<()> {
    if minutes > 90 {
        bail!("Sleep timer must be 0–90 minutes");
    }
    headset_command(&[6, 0x53, minutes])
}
pub fn battery() -> Result<String> {
    let d = open(ARCTIS, 3)?;
    let mut req = [0u8; 31];
    req[0] = 6;
    req[1] = 0x12;
    if d.write(&req)? != req.len() {
        bail!("Incomplete battery query");
    }
    let deadline = Instant::now() + Duration::from_millis(1000);
    let mut p = [0u8; 31];
    loop {
        let remaining = deadline
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(i32::MAX as u128) as i32;
        if remaining == 0 {
            bail!("Headset battery query timed out");
        }
        let n = d.read_timeout(&mut p, remaining)?;
        if n == 0 {
            bail!("Headset did not return a battery response");
        }
        if n >= 2 && p[0] == 6 && p[1] == 0x12 {
            return parse_battery(&p[..n]);
        }
    }
}
pub fn parse_battery(p: &[u8]) -> Result<String> {
    if p.len() < 4 || p[0] != 6 || p[1] != 0x12 {
        bail!("Headset did not return a complete battery response");
    }
    if p[2] == 1 {
        return Ok("Headset off / disconnected".into());
    }
    if p[3] > 100 {
        bail!("Unexpected battery response {p:02x?}");
    }
    Ok(format!("{}%", p[3]))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oled_bounds() {
        let mut px = vec![0; 5120];
        px[0] = 255;
        px[5119] = 255;
        let p = oled_packet(&px).unwrap();
        assert_eq!(p.len(), 642);
        assert_eq!(p[0], 0x61);
        assert_eq!(p[1], 128);
        assert_eq!(p[640], 1);
        assert_eq!(p[641], 0);
        assert!(oled_packet(&[]).is_err());
    }
    #[test]
    fn lighting_bounds() {
        let p = rgb_packet([255, 100, 0], 0.5, &[(4, [0, 0, 255])]);
        assert_eq!(p.len(), 643);
        assert_eq!(&p[..7], &[0, 0x3a, 112, 4, 0, 0, 128]);
        assert!(3 + usize::from(p[2]) * 4 <= p.len());
    }
    #[test]
    fn battery_invalid() {
        assert!(parse_battery(&[0, 0]).is_err());
        assert!(parse_battery(&[1, 2, 0, 50]).is_err());
        assert!(parse_battery(&[6, 0x12, 0, 101]).is_err());
        assert!(parse_battery(&[6, 0x12, 1, 0]).unwrap().contains("off"));
        assert_eq!(parse_battery(&[6, 0x12, 0, 82]).unwrap(), "82%");
    }
    #[test]
    fn clock_format() {
        let text = local_clock_text();
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].len(), 8);
    }
}
