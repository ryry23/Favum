use super::ImagingError;
use std::io::{BufRead, Seek};
pub(super) struct RowBinner {
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
    input_bgr: bool,
    force_opaque: bool,
    run_lens: Vec<usize>,
    sum: Vec<[u64; 4]>,
    rows_in_band: u64,
    bgra: Vec<u8>,
    band: u32,
}

impl RowBinner {
    pub(super) fn new(width: u32, height: u32, dst_w: u32, dst_h: u32, channels: usize) -> Self {
        Self::with_layout(width, height, dst_w, dst_h, channels, false, false)
    }

    pub(super) fn with_layout(
        width: u32,
        height: u32,
        dst_w: u32,
        dst_h: u32,
        channels: usize,
        input_bgr: bool,
        force_opaque: bool,
    ) -> Self {
        let mut run_lens = vec![0usize; dst_w as usize];
        let mut num = 0u64;
        let step = u64::from(dst_w);
        let denom = u64::from(width);
        let mut dx = 0usize;
        for _ in 0..width {
            while num >= denom {
                num -= denom;
                dx += 1;
            }
            run_lens[dx] += 1;
            num += step;
        }
        Self {
            width,
            height,
            dst_w,
            dst_h,
            channels,
            input_bgr,
            force_opaque,
            run_lens,
            sum: vec![[0u64; 4]; dst_w as usize],
            rows_in_band: 0,
            bgra: Vec::with_capacity((dst_w * dst_h * 4) as usize),
            band: 0,
        }
    }

    fn flush(&mut self) {
        let rows = self.rows_in_band;
        let opaque = self.force_opaque || self.channels == 1 || self.channels == 3;
        for (px, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
            let n = (run as u64 * rows).max(1);
            let (b, g, r, a) = if opaque {
                let (b, g, r) = if self.input_bgr {
                    ((px[0] / n) as u8, (px[1] / n) as u8, (px[2] / n) as u8)
                } else {
                    ((px[2] / n) as u8, (px[1] / n) as u8, (px[0] / n) as u8)
                };
                (b, g, r, 255u8)
            } else {
                let sum_a = px[3];
                let a = (sum_a / n) as u8;
                if sum_a == 0 {
                    (0, 0, 0, 0)
                } else if self.input_bgr {
                    (
                        (px[0] / sum_a) as u8,
                        (px[1] / sum_a) as u8,
                        (px[2] / sum_a) as u8,
                        a,
                    )
                } else {
                    (
                        (px[2] / sum_a) as u8,
                        (px[1] / sum_a) as u8,
                        (px[0] / sum_a) as u8,
                        a,
                    )
                }
            };
            self.bgra.extend_from_slice(&[b, g, r, a]);
            *px = [0; 4];
        }
        self.rows_in_band = 0;
    }

    pub(super) fn begin_row(&mut self, y: u32) {
        let dy = ((u64::from(y) * u64::from(self.dst_h)) / u64::from(self.height)) as u32;
        if dy != self.band {
            self.flush();
            self.band = dy;
        }
    }

    pub(super) fn push_row(&mut self, row: &[u8]) {
        let expected = self.width as usize * self.channels;
        let mut pixels = &row[..expected];
        self.rows_in_band += 1;
        match self.channels {
            1 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run);
                    pixels = rest;
                    let mut g = 0u32;
                    for &v in chunk {
                        g += u32::from(v);
                    }
                    let g = u64::from(g);
                    slot[0] += g;
                    slot[1] += g;
                    slot[2] += g;
                }
            }
            2 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run * 2);
                    pixels = rest;
                    let (mut g, mut a) = (0u32, 0u32);
                    if self.force_opaque {
                        for p in chunk.as_chunks::<2>().0 {
                            g += u32::from(p[0]);
                        }
                    } else {
                        for p in chunk.as_chunks::<2>().0 {
                            let pa = u32::from(p[1]);
                            g += u32::from(p[0]) * pa;
                            a += pa;
                        }
                    }
                    let g = u64::from(g);
                    slot[0] += g;
                    slot[1] += g;
                    slot[2] += g;
                    slot[3] += u64::from(a);
                }
            }
            3 => {
                for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                    let (chunk, rest) = pixels.split_at(run * 3);
                    pixels = rest;
                    let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                    for p in chunk.as_chunks::<3>().0 {
                        r += u32::from(p[0]);
                        g += u32::from(p[1]);
                        b += u32::from(p[2]);
                    }
                    slot[0] += u64::from(r);
                    slot[1] += u64::from(g);
                    slot[2] += u64::from(b);
                }
            }
            _ => {
                if self.force_opaque {
                    for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                        let (chunk, rest) = pixels.split_at(run * 4);
                        pixels = rest;
                        let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
                        for p in chunk.as_chunks::<4>().0 {
                            r += u32::from(p[0]);
                            g += u32::from(p[1]);
                            b += u32::from(p[2]);
                        }
                        slot[0] += u64::from(r);
                        slot[1] += u64::from(g);
                        slot[2] += u64::from(b);
                    }
                } else {
                    for (slot, &run) in self.sum.iter_mut().zip(self.run_lens.iter()) {
                        let (chunk, rest) = pixels.split_at(run * 4);
                        pixels = rest;
                        let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
                        for p in chunk.as_chunks::<4>().0 {
                            let pa = u32::from(p[3]);
                            r += u32::from(p[0]) * pa;
                            g += u32::from(p[1]) * pa;
                            b += u32::from(p[2]) * pa;
                            a += pa;
                        }
                        slot[0] += u64::from(r);
                        slot[1] += u64::from(g);
                        slot[2] += u64::from(b);
                        slot[3] += u64::from(a);
                    }
                }
            }
        }
    }

    pub(super) fn finish(mut self) -> Result<Vec<u8>, ImagingError> {
        self.flush();
        let expected = (self.dst_w * self.dst_h * 4) as usize;
        if self.bgra.len() != expected {
            return Err(ImagingError::Message("cannot read image".into()));
        }
        Ok(self.bgra)
    }
}

pub(super) fn bin_rows_png<R: BufRead + Seek>(
    reader: &mut png::Reader<R>,
    width: u32,
    height: u32,
    dst_w: u32,
    dst_h: u32,
    channels: usize,
) -> Result<Vec<u8>, ImagingError> {
    let row_len = width as usize * channels;
    let mut binner = RowBinner::new(width, height, dst_w, dst_h, channels);
    for y in 0..height {
        binner.begin_row(y);
        let Some(next) = reader
            .next_row()
            .map_err(|e| ImagingError::Message(e.to_string()))?
        else {
            break;
        };
        let data = next.data();
        if data.len() < row_len {
            return Err(ImagingError::Message("cannot read image".into()));
        }
        binner.push_row(data);
    }
    binner.finish()
}
