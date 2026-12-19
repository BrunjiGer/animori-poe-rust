//! Stack quantities on fixed-size PC stash slots. No item or slot priors.
//! A bright facet on an icon can have the same ink density as a digit.
//! Require both the light stroke and its separate dark outline, in each
//! of three height bands. Never return a prefix of a doubtful number.
use crate::{counts::pixel, ritual_model::Rect, scan::Shot};

// Sparse contrast measurements for 0..9 at nominal scale, not item images.
// Each pair of rows samples 24 light and 24 dark landmarks, encoded as
// (y - 4) * 13 + (x + 1). Spacing is independent of a slot's outer width.
#[rustfmt::skip]
const FEATURES:[[[u8;24];2];10]=[
    // 0
    [[43,203,144,115,61,198,93,152,46,68,86,159,179,88,113,118,141,177,200,57,127,132,171,186],
     [29,216,103,143,35,95,138,211,180,78,160,72,176,32,142,63,183,53,99,120,187,205,70,104]],
    // 1
    [[43,200,121,83,160,67,55,57,69,95,109,135,174,186,44,54,56,70,82,96,108,122,134,147],
     [29,214,120,71,162,79,185,32,110,40,81,136,146,188,211,30,31,41,45,58,80,84,94,97]],
    // 2
    [[41,203,111,183,147,58,187,66,73,122,172,43,84,198,55,136,189,201,42,44,45,53,54,57],
     [27,217,169,100,33,121,212,78,69,150,30,173,208,61,145,178,96,125,52,80,175,210,214,47]],
    // 3
    [[42,226,138,60,121,190,98,223,45,67,163,201,123,165,56,72,86,109,212,215,43,44,46,54],
     [28,239,126,47,107,192,209,162,70,199,229,31,87,79,134,153,236,81,96,33,40,61,84,112]],
    // 4
    [[46,229,145,125,95,175,167,85,120,150,160,178,202,171,58,60,83,99,109,111,134,164,190,47],
     [32,243,144,155,110,187,69,192,106,227,35,147,183,136,153,181,185,44,81,122,132,201,241,33]],
    // 5
    [[41,225,124,47,105,189,57,108,222,80,135,151,162,200,43,45,55,59,110,177,211,214,42,44],
     [27,239,125,35,117,208,191,70,147,65,198,30,73,94,215,236,97,152,174,32,68,91,119,234]],
    // 6
    [[18,203,118,100,36,184,68,153,108,200,146,21,43,93,97,125,164,173,127,144,32,54,111,120],
     [4,217,130,101,24,211,82,150,40,46,167,8,134,170,188,62,85,91,29,57,109,128,161,192]],
    // 7
    [[41,224,124,48,174,57,86,97,135,185,46,43,55,60,72,149,160,199,210,42,44,45,47,54],
     [27,238,125,36,159,83,31,188,196,67,87,121,235,150,213,29,33,62,53,109,162,171,28,30]],
    // 8
    [[17,203,144,98,80,48,198,152,121,20,41,73,83,125,171,46,123,177,200,29,31,34,55,94],
     [3,216,130,75,209,149,8,70,79,140,159,40,169,179,36,99,187,43,106,134,176,5,14,45]],
    // 9
    [[43,223,153,133,74,216,79,112,149,213,46,177,68,101,106,160,72,127,138,58,60,86,94,118],
     [29,241,115,144,221,163,48,78,84,199,205,121,167,237,32,124,53,69,75,117,172,188,95,141]],
];
const ADVANCE: [i32; 10] = [11, 7, 10, 10, 12, 10, 11, 10, 10, 12];
const WIDTH: usize = 144;
struct Field {
    a: Vec<f32>,
}
impl Field {
    fn sample(s: &Shot, r: Rect, scale: f64) -> Option<Self> {
        Self::sample_at(s,r,scale,1.,0.)
    }
    fn sample_at(s: &Shot, r: Rect, scale: f64, glyph:f64, indent:f32) -> Option<Self> {
        if !(0.62..=2.55).contains(&scale)
            || r.x < 0
            || r.y < 0
            || r.h.abs_diff(r.w) > 4
            || !(60.0..=74.0).contains(&(r.w as f64 / scale))
            || r.x.checked_add(r.w)? > s.width as i32
            || r.y.checked_add(r.h)? > s.height as i32
        {
            return None;
        }
        // Correct for the sampling phase of resized screenshots. A 64px Essence
        // slot uses the same type size as a 70px currency slot.
        let mut a = Vec::with_capacity(WIDTH * 56);
        let coord = |i: usize| ((((i + 1) as f32 * 0.5 - 3.) * glyph as f32 + 3.)*scale as f32 - 0.5).max(0.);
        let value = |x: i32, y: i32| {
            if x >= r.w || y >= r.h {
                return 0.;
            }
            let [b, g, red] = pixel(s, r.x + x, r.y + y);
            b.min(g).min(red) as f32
        };
        for y in 0..56 {
            let py = coord(y);
            for x in 0..WIDTH {
                let px = coord(x) + indent * scale as f32;
                let row = |j| {
                    value(px as i32, j) * (1. - px.fract()) + value(px as i32 + 1, j) * px.fract()
                };
                a.push(row(py as i32) * (1. - py.fract()) + row(py as i32 + 1) * py.fract());
            }
        }
        Some(Self { a })
    }
    fn get(&self, x: i32, y: i32) -> f32 {
        self.a[y as usize * WIDTH + x as usize]
    }
    fn cost(&self, left: i32, dy: i32, digit: usize) -> i32 {
        let avg = |s: &[u8]| {
            s.iter()
                .map(|&v| {
                    self.get(
                        left + 2 * (i32::from(v % 13) - 1),
                        dy + 2 * (4 + i32::from(v / 13)),
                    )
                })
                .sum::<f32>()
                / 24.
        };
        let [ink, outline] = &FEATURES[digit];
        (255. - avg(ink) + avg(outline)).round() as i32
    }
    fn strength(&self, x: i32, y: i32, d: usize) -> [i32; 6] {
        let mut v = [0.; 6];
        let mut t = [0; 6];
        for (n, s) in FEATURES[d].iter().enumerate() {
            for &p in s {
                let a = i32::from(p % 13) - 1;
                let b = 4 + i32::from(p / 13);
                let idx = n * 3
                    + if b < 10 {
                        0
                    } else if b < 16 {
                        1
                    } else {
                        2
                    };
                v[idx] += self.get(x + 2 * a, y + 2 * b);
                t[idx] += 1;
            }
        }
        std::array::from_fn(|i| (v[i] / t[i] as f32).round() as i32)
    }

    fn masked(&self, left: i32, baseline: i32) -> bool {
        // A tooltip edge, flat banner or clipped block through the number.
        // A natural gap between digits is not by itself an occlusion.
        let x0 = (left + 5).min(WIDTH as i32 - 24);
        // A hard black rectangle can erase only the lower half of the
        // next glyph, leaving the first digit intact. Detect the whole
        // flat region before accepting that prefix as a complete stack.
        if (33..=46).all(|y| (0..18).all(|x| self.get(x0+x,y)<1.))
            && (13..=28).any(|y| (0..18).any(|x| self.get(x0+x,y)>115.))
        {
            return true;
        }
        let row = |j| {
            (0..11)
                .map(|x| self.get(x0 + 2 * x, j))
                .fold((255.0f32, 0.0f32, 0.0f32), |(lo, hi, s), v| {
                    (lo.min(v), hi.max(v), s + v / 11.)
                })
        };
        for y in (baseline + 12..=baseline + 40).step_by(2) {
            let (low, high, mean) = row(y);
            if high - low > 8. {
                continue;
            }
            for sign in [-1, 1] {
                let (l, h, m) = row(y + sign * 2);
                let (_, _, v) = row(y - sign * 4);
                if h - l < 12.
                    && (m - mean).abs() < 10.
                    && ((mean >= 45. && (v - mean).abs() > 35.) || mean < 1. && v > 110.)
                {
                    return true;
                }
            }
        }
        false
    }
    // Thousands are displayed with an abbreviated K in a specialist tab.
    // Its stem can look like a one. Test both diagonals against the dark
    // inner gaps before accepting any prefix or digit at that position.
    fn thousands(&self, left: i32, baseline: i32, scale: f64) -> bool {
        for x in (left - 5)..=(left + 5).min(WIDTH as i32 - 21) {
            for y in baseline - 2..=baseline + 2 {
                let p = |a: i32, b: i32| self.get(x + 2 * a, y + 2 * b);
                let stem = (p(1, 5) + p(1, 9) + p(1, 13) + p(1, 17)) * 0.25;
                if stem < 229. || p(1, 4).min(p(1, 18)) < 135. {
                    continue;
                }
                let high = (p(8, 5) + p(6, 8) + p(4, 10)) / 3.;
                let low = (p(5, 13) + p(6, 15) + p(8, 18)) / 3.;
                let gap = (p(3, 7)
                    + p(4, 6)
                    + p(6, 10)
                    + p(7, 12)
                    + p(8, 14)
                    + p(3, 15)
                    + p(5, 16)
                    + p(6, 18))
                    / 8.;
                // Test each stroke individually. Strong digits (e.g. 60)
                // share some landmarks but do not have all three strokes.
                let threshold = if (scale - 1.).abs() < 0.001 {
                    140.
                } else if scale < 0.90 {
                    76.
                } else {
                    96.
                };
                if stem.min(high).min(low) - gap > threshold {
                    return true;
                }
            }
        }
        false
    }
    // At small scales a bright metallic reflection just beyond a stack
    // can resemble two light strokes. Every numeral needs a dark outline
    // through this band. Require uninterrupted light across a full glyph
    // width and a real highlight before discounting the continuation.
    fn unoutlined_glint(&self, left: i32, baseline: i32) -> bool {
        let mut highlight = false;
        for y in baseline + 14..=baseline + 22 {
            for dx in 0..=18 {
                let v = self.get(left + dx, y);
                if v < 92.0 {
                    return false;
                }
                highlight |= v >= 238.;
            }
        }
        highlight
    }
    fn read(&self, scale: f64) -> Option<u32> {
        self.decode(scale, None).or_else(|| {
            if !(0.62..1.0).contains(&scale) { return None; }
            // Bilinear downscaling can wash out a white stroke. Recheck the
            // same samples with two levels of local contrast. Both readings
            // must agree, including the end of the stack. Never rescan.
            let recover = |gain: f32| {
                let mut a = self.a.clone();
                for y in 3..53 {
                    for x in 3..WIDTH - 3 {
                        let i = y * WIDTH + x;
                        let nearby = (self.a[i-3] + self.a[i+3]
                            + self.a[i-3*WIDTH] + self.a[i+3*WIDTH]) * 0.25;
                        a[i] = (self.a[i] + gain * (self.a[i] - nearby)).clamp(0., 255.);
                    }
                }
                Field { a }.decode(scale, Some(self))
            };
            let value = recover(0.70)?;
            (recover(0.90)? == value).then_some(value)
        })
    }
    fn decode(&self, scale: f64, original: Option<&Self>) -> Option<u32> {
        // Native pixels permit a stronger test than resampled pixels. Reject
        // a partial match even if it wins the vote by a large margin.
        let (limit, separation, white, contrast, tail) = if (scale - 1.).abs() < 0.001 {
            (105, 35, 201, 110, 96)
        } else if scale < 0.90 {
            (190, 10, 150, 36, 43)
        } else {
            (170, 15, 165, 65, 75)
        };
        let mut left = 16;
        let mut baseline = 0;
        let mut number = 0;
        let mut confident = true;
        for index in 0..=5 {
            let (span, top, bottom) = if index == 0 {
                (5, -5, 6)
            } else {
                (3, baseline - 1, baseline + 1)
            };
            if left + span + 22 >= WIDTH as i32
                || index > 0 && (self.thousands(left, baseline, scale)
                    || original.is_some_and(|f| f.thousands(left, baseline, scale)))
            {
                return None;
            }
            let mut best = [(999, 0, 0, 0); 10];
            for (digit, hit) in best.iter_mut().enumerate() {
                for y in top..=bottom {
                    for x in left - span..=left + span {
                        *hit = (*hit).min((self.cost(x, y, digit), digit, x, y));
                    }
                }
            }
            best.sort_unstable();
            let (cost, digit, x, y) = best[0];
            let levels = self.strength(x, y, digit);
            let diff = |i: usize| levels[i] - levels[i + 3];
            let strong = cost < 170 && (0..3).all(|i| diff(i) >= 80 && levels[i] >= 165);
            let margin = if scale < 0.90 && strong {
                8
            } else {
                separation
            };
            if cost > limit
                || best[1].0 - cost < margin
                || (0..3).any(|i| levels[i] < white || diff(i) < contrast)
            {
                if index == 0 {
                    return None;
                }
                // Inconclusive continuation: e.g. 11 on a pale crystal must not
                // silently become 1 if the final stroke was obscured.
                let trailing = best.iter().any(|&(loss, d, px, py)| {
                    if loss > 225 {
                        return false;
                    }
                    let v = self.strength(px, py, d);
                    (0..3).filter(|&i| v[i] - v[i + 3] >= tail).count() >= 2
                });
                let reflection = trailing && index >= 2 && confident && scale < 0.90
                    && cost > 200 && self.unoutlined_glint(left, baseline);
                let masked = self.masked(left, baseline)
                    || original.is_some_and(|f| f.masked(left, baseline));
                return ((!trailing || reflection) && !masked).then_some(number);
            }
            if index == 0 {
                if digit == 0 {
                    return None;
                }
                baseline = y;
            }
            if let Some(raw) = original {
                // Each accepted digit must have a genuine, well-outlined
                // stroke before restoring contrast, including the final one.
                let v = raw.strength(x, y, digit);
                if raw.cost(x,y,digit) > 181 || (0..3).any(|i| v[i] < 115 || v[i]-v[i+3] < 36) {
                    return None;
                }
            }
            confident &= strong && best[1].0 - cost >= 18;
            number = number * 10 + digit as u32;
            left = x + 2 * ADVANCE[digit];
        }
        None
    }
}
pub(crate) fn read(s: &Shot, r: Rect, scale: f64) -> Option<u32> {
    Field::sample(s, r, scale)?.read(scale)
}

// Stash digits use a common glyph scale for the entire tab. A small change
// in UI text size is not a reason to accept a lower confidence match.
// Keep the native decision unless multiple other stacks agree on a better
// sampling scale. Use the same pixels even for the secondary checks.
pub(crate) fn orb_counts(s:&Shot, cells:&[crate::ritual_model::Cell], counts:&mut [Option<u32>], scale:f64){
    if cells.len()<4 || cells.len()!=counts.len() {return}
    let mut lines=Vec::new();
    for (index,c) in cells.iter().enumerate() {
        let r=c.rect;
        if r.w<39 || r.h.abs_diff(r.w)>2 || crate::fixed_tabs::edge(s,r,scale)<2 {continue;}
        let Some(f)=Field::sample(s,r,scale) else{continue};
        // Meter the first glyph only. For a single digit the right half
        // of a two-glyph sample may be bright, unrelated item artwork.
        let mut peaks:Vec<_>= (11..38).flat_map(|y| (12..30).map(move |x|(x,y))).map(|(x,y)|f.get(x,y)as u8).collect();
        peaks.sort_unstable();
        let peak=peaks[peaks.len()-12];
        let low=peaks[peaks.len()/10];
        // Require a real outlined glyph, not just flat dark artwork.
        let gain=if (145..229).contains(&peak) && low<70 && peak-low>=116{
            (250./f32::from(peak)).min(1.52)
        }else{1.};
        lines.push((index,r,gain));
    }
    if lines.len()<4 {return}
    let vote=|r:Rect,gain:f32,k:f64,indent:f32|->Option<u32>{
        let mut field=Field::sample_at(s,r,scale,k,indent)?;
        if gain>1. {
            for v in &mut field.a{*v=(*v*gain).min(255.)}
        }
        field.read(scale*k)
    };

    let mut choices=vec![];
    for percent in [100,92,108]{
        let k=percent as f64/100.;
        let votes=lines.iter().map(|&(_,r,g)|vote(r,g,k,0.)).collect::<Vec<_>>();
        let n=votes.iter().flatten().count();
        choices.push((n,k,votes));
    }
    let before=choices[0].0;
    choices.sort_by_key(|(n,_,_)|std::cmp::Reverse(*n));
    let (_,k,_) = &choices[0];
    let changed=*k!=1. && choices[0].0>=before+3 && choices[0].0*2>=lines.len() && choices[0].0>=choices[1].0+3;
    let k=if changed{*k}else{1.0};
    let selected=choices.iter().find(|x|x.1==k).unwrap();
    for (i,&(index,r,gain)) in lines.iter().enumerate(){
        let old=counts[index];
        if !changed && (old.is_some() || gain==1.) {continue;}
        let primary=selected.2[i];
        let votes=[vote(r,gain,k-0.012,0.),primary,vote(r,gain,k+0.012,0.)];
        let accepted=primary.filter(|v|votes.iter().flatten().all(|x|x==v)&&votes.iter().flatten().count()>=2);
        if changed && let Some(n)=old && votes.iter().flatten().any(|&v|v!=n){
            counts[index]=None;
        }else if old.is_none(){counts[index]=accepted}
    }
    // Some layouts inset the number a few pixels farther from the left.
    // Require agreement at two offsets and a repeated, tab-wide effect.
    // Never replace an existing count or read the adjacent cell.
    if !changed && lines.len()>=8 && selected.0*5<lines.len()*4 {
        let mut recovered=Vec::new();
        let mut anchors=0;
        for &(i,r,gain) in &lines {
            let Some(n)=vote(r,gain,1.,2.) else {continue};
            if vote(r,gain,1.,3.)!=Some(n) {continue}
            if let Some(old)=counts[i] {
                if old!=n {return}
                anchors+=1;
            }else{recovered.push((i,n))}
        }
        if anchors>=4 && recovered.len()>=3 && (anchors+recovered.len())*4>=lines.len()*3 {
            for (i,n) in recovered {counts[i]=Some(n);}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_flat_or_clipped_fields_at_multiple_scales() {
        for scale in [0.67, 0.75, 1., 1.25, 1.5, 2.] {
            let w = (70.0f64 * scale).round() as i32;
            let r = Rect {
                x: 0,
                y: 0,
                w,
                h: w,
            };
            for tone in [0, 140, 255] {
                let s = Shot {
                    width: w as u32,
                    height: w as u32,
                    bgra: vec![tone; (w * w * 4) as usize],
                    origin: (0, 0),
                };
                assert_eq!(read(&s, r, scale), None);
                assert_eq!(read(&s, Rect { x: 1, ..r }, scale), None);
                assert_eq!(read(&s, Rect { y: -1, ..r }, scale), None);
                assert_eq!(read(&s, r, f64::NAN), None);
            }
        }
    }

    // Construct evidence in feature space, independent of any stash image.
    fn mark(field: &mut Field, left: usize, digit: usize, obscured: bool) {
        for (kind, points) in FEATURES[digit].iter().enumerate() {
            for &point in points {
                let x = left + 2 * usize::from(point % 13) - 2;
                let y = 2 * (4 + usize::from(point / 13));
                if !obscured || y < 32 {
                    field.a[y * WIDTH + x] = if kind == 0 { 255. } else { 0. };
                }
            }
        }
    }
    #[test]
    fn a_dark_outline_flat_banner_or_clipped_digit_is_not_a_glint() {
        let mut field = Field { a: vec![172.; WIDTH * 56] };
        assert!(!field.unoutlined_glint(55, 0));
        field.a[16 * WIDTH + 58] = 250.;
        assert!(field.unoutlined_glint(55, 0));
        field.a[19 * WIDTH + 70] = 44.;
        assert!(!field.unoutlined_glint(55, 0));
        for scale in [0.72, 0.8, 0.85] {
            let mut partial = Field { a: vec![92.; WIDTH * 56] };
            mark(&mut partial,16,1,false);
            mark(&mut partial,30,1,false);
            mark(&mut partial,44,1,true);
            assert_eq!(partial.read(scale), None);
        }
    }
    #[test]
    fn obscured_second_digit_never_becomes_its_prefix() {
        let mut raw = Field { a: vec![92.; WIDTH * 56] };
        mark(&mut raw, 16, 1, false);
        mark(&mut raw, 30, 1, false);
        assert_eq!(raw.read(0.67), Some(11));
        for y in 30..56 {
            for x in 28..WIDTH {
                raw.a[y * WIDTH + x] = 0.;
            }
        }
        assert!(raw.masked(30, 0));
        assert_eq!(raw.read(0.67), None);
    }

    #[test]
    fn contrast_recovery_cannot_invent_a_digit_on_a_flat_patch() {
        for scale in [0.64, 0.75, 0.85, 0.92] {
            let mut faint = Field { a: vec![87.; WIDTH * 56] };
            mark(&mut faint, 16, 7, false);
            for p in &mut faint.a {
                *p = 84. + 0.25 * *p;
            }
            assert_eq!(faint.read(scale), None);
        }
    }
    #[test]
    fn no_zero_or_guessed_prefix_after_occlusion() {
        for scale in [0.75, 1., 1.25, 1.5] {
            let empty = || Field {
                a: vec![92.; WIDTH * 56],
            };
            let mut zero = empty();
            mark(&mut zero, 16, 0, false);
            assert_eq!(zero.read(scale), None);
            let mut intact = empty();
            mark(&mut intact, 16, 1, false);
            assert_eq!(intact.read(scale), Some(1));
            mark(&mut intact, 30, 1, false);
            assert_eq!(intact.read(scale), Some(11));
            let mut partial = empty();
            mark(&mut partial, 16, 1, false);
            mark(&mut partial, 30, 1, true);
            assert_eq!(partial.read(scale), None);
        }
    }
}

#[cfg(test)]
#[test]
fn abbreviation_requires_both_arms_and_a_stem() {
    let mut f = Field {
        a: vec![0.; WIDTH * 56],
    };
    let left = 52;
    for (x, y) in [
        (1, 4),
        (1, 5),
        (1, 9),
        (1, 13),
        (1, 17),
        (1, 18),
        (8, 5),
        (6, 8),
        (4, 10),
    ] {
        f.a[WIDTH * y * 2 + left + x * 2] = 255.;
    }
    assert!(!f.thousands(left as i32, 0, 1.));
    for (x, y) in [(5, 13), (6, 15), (8, 18)] {
        f.a[WIDTH * y * 2 + left + x * 2] = 255.;
    }
    assert!(f.thousands(left as i32, 0, 1.));
}
