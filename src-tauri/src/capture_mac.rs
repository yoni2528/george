//! Native frames stay in memory. Only the frame we keep needs a JPEG.
use core_foundation::base::TCFType;
use core_foundation::data::{CFData, CFDataRef};

extern "C" {
    fn george_frame(x: f64, y: f64, w: f64, h: f64, width: usize, height: usize, pixels: *mut u8) -> i32;
    fn george_jpeg(width: usize, height: usize, pixels: *mut u8) -> CFDataRef;
}

pub struct Frame {
    pixels: Vec<u8>,
    width: usize,
    height: usize,
}

impl Frame {
    pub fn capture([x, y, w, h]: [f64; 4], width: usize, height: usize) -> Option<Self> {
        let len = width.checked_mul(height)?.checked_mul(4)?;
        if len == 0 || len > 128 * 1024 * 1024 {
            return None;
        }
        let mut pixels = vec![0; len];
        // Synchronous write of exactly width * height BGRA pixels.
        let ok = unsafe { george_frame(x, y, w, h, width, height, pixels.as_mut_ptr()) };
        (ok != 0).then_some(Self { pixels, width, height })
    }

    // Sample the interior on a grid. Menu bar clocks and a few blinking pixels
    // shouldn't keep an otherwise stable page waiting. Never used to verify a click.
    pub fn sample(&self) -> Vec<u8> {
        let mut sample = Vec::with_capacity(160 * 96);
        for row in 0..96 {
            let y = (self.height * (row + 4)) / 100;
            for col in 0..160 {
                let x = self.width * col / 160;
                let i = (y * self.width + x) * 4;
                let [b, g, r] = [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2]];
                sample.push(((b as u16 + 2 * g as u16 + r as u16) / 4) as u8);
            }
        }
        sample
    }

    pub fn jpeg(mut self) -> Result<Vec<u8>, String> {
        let bytes = unsafe { george_jpeg(self.width, self.height, self.pixels.as_mut_ptr()) };
        if bytes.is_null() {
            return Err("George couldn't encode the picture.".into());
        }
        Ok(unsafe { CFData::wrap_under_create_rule(bytes) }.bytes().to_vec())
    }
}
