//! The app's original slanted A, drawn from vectors on the target icon grid.
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconFromResourceEx, HICON};

const SHADE: [u8; 3] = [20, 20, 22];
const EDGE: [u8; 3] = [84, 32, 33];
const RED: [u8; 3] = [176, 35, 45];
const PAPER: [u8; 3] = [246, 232, 204];

fn shape(x: f64, y: f64, coords: &[(f64, f64)]) -> bool {
    let mut hit = false;
    let mut previous = coords[coords.len() - 1];
    for &p in coords {
        if (previous.1 > y) != (p.1 > y)
            && x < (p.0 - previous.0) * (y - previous.1) / (p.1 - previous.1) + previous.0
        {
            hit = !hit;
        }
        previous = p;
    }
    hit
}

pub fn pixels(side: u32) -> Vec<u8> {
    let n = side.clamp(12, 128);
    let mut output = Vec::with_capacity((n * n * 4) as usize);
    for iy in 0..n {
        for ix in 0..n {
            let (mut sum, mut samples) = ([0u32; 3], 0u32);
            for sy in 0..4 {
                for sx in 0..4 {
                    let x = (ix as f64 + (sx as f64 + 0.5) / 4.) * 32. / n as f64;
                    let y = (iy as f64 + (sy as f64 + 0.5) / 4.) * 32. / n as f64;
                    if !shape(
                        x,
                        y,
                        &[
                            (2., 4.),
                            (27., 2.),
                            (31., 6.),
                            (31., 26.),
                            (27., 30.),
                            (1., 31.),
                            (1., 5.),
                        ],
                    ) {
                        continue;
                    }
                    let mut colour = EDGE;
                    if shape(
                        x,
                        y,
                        &[
                            (3., 5.),
                            (26.5, 3.),
                            (30., 6.5),
                            (30., 25.5),
                            (26.5, 29.),
                            (2., 30.),
                            (2., 6.),
                        ],
                    ) {
                        colour = SHADE;
                        if shape(
                            x,
                            y,
                            &[(2., 6.), (26.5, 3.), (30., 6.5), (30., 11.), (2., 13.5)],
                        ) || shape(x, y, &[(2., 26.), (30., 24.), (26.5, 29.), (2., 30.)])
                        {
                            colour = RED;
                        }
                        // The wedge crossbar is deliberately wide enough to stay
                        // legible at 16 pixels; the counter remains negative space.
                        if shape(
                            x,
                            y,
                            &[
                                (6.8, 24.3),
                                (14.9, 7.8),
                                (20.5, 7.4),
                                (25., 24.),
                                (20., 24.),
                                (18.9, 20.3),
                                (14.5, 21.1),
                                (12.9, 24.3),
                            ],
                        ) && !shape(x, y, &[(14.9, 17.4), (17.6, 11.6), (19., 16.4)])
                        {
                            colour = PAPER;
                        }
                        if shape(x, y, &[(11., 23.), (24.9, 18.1), (24.5, 19.8), (10., 24.1)]) {
                            colour = RED;
                        }
                    }
                    for k in 0..3 {
                        sum[k] += colour[k] as u32;
                    }
                    samples += 1;
                }
            }
            // HICON stores BGR with premultiplied alpha; expose RGBA for QA.
            output.extend(sum.into_iter().map(|x| (x / 16) as u8));
            output.push((samples * 255 / 16) as u8);
        }
    }
    output
}

pub unsafe fn load(side: u32) -> HICON {
    let n = side.clamp(12, 128);
    let picture = pixels(n);
    let stride = n.div_ceil(32) * 4;
    let mask_bytes = n * stride;
    let mut dib = Vec::with_capacity(40 + (n * n * 4 + mask_bytes) as usize);
    let put = |b: &mut Vec<u8>, v: u32| b.extend(v.to_le_bytes());
    for v in [40, n, n * 2, 0x0020_0001, 0, 0, 0, 0, 0, 0] {
        put(&mut dib, v);
    }
    for y in (0..n).rev() {
        for x in 0..n {
            let i = ((y * n + x) * 4) as usize;
            dib.extend([picture[i + 2], picture[i + 1], picture[i], picture[i + 3]]);
        }
    }
    let mask_start = dib.len();
    dib.resize(mask_start + mask_bytes as usize, 0);
    for y in 0..n {
        for x in 0..n {
            if picture[(((n - 1 - y) * n + x) * 4 + 3) as usize] == 0 {
                dib[mask_start + (y * stride + x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
    }
    unsafe {
        CreateIconFromResourceEx(
            dib.as_mut_ptr(),
            dib.len() as u32,
            1,
            0x0003_0000,
            n as i32,
            n as i32,
            0,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_a_reads_at_each_shell_size() {
        for n in [16, 20, 24, 32, 48] {
            let p = pixels(n);
            assert_eq!(p.len(), (n * n * 4) as usize);
            assert_eq!(p[3], 0);
            assert!(p.chunks_exact(4).any(|a| a[..3] == PAPER && a[3] == 255));
            assert!(p.chunks_exact(4).any(|a| a[..3] == RED && a[3] == 255));
            assert!(p.chunks_exact(4).any(|a| a[..3] == SHADE && a[3] == 255));
        }
    }
}
