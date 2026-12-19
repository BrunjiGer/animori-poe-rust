use crate::{scan::Shot, stash::root};
use flate2::read::GzDecoder;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{self, Read},
    sync::OnceLock,
};

const W: usize = 24;
const H: usize = 48;
const N: usize = W * H;
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub(crate) fn contains(self, r: Self) -> bool {
        r.w > 0 && r.h > 0 && r.x >= self.x && r.y >= self.y
            && r.x.checked_add(r.w).zip(self.x.checked_add(self.w)).is_some_and(|(a,b)| a <= b)
            && r.y.checked_add(r.h).zip(self.y.checked_add(self.h)).is_some_and(|(a,b)| a <= b)
    }
}
#[derive(Debug)]
pub struct Cell {
    pub name: Option<String>,
    pub rect: Rect,
    pub confidence: f64,
}
struct Template {
    n: String,
    art: [u8; 8],
    trained: bool,
    gray: Vec<u8>,
    edge: Vec<u16>,
    mask: Vec<u8>,
    hue: Vec<u8>,
}
struct Model(BTreeMap<(usize, usize), Vec<Template>>);
static MODEL: OnceLock<Option<Model>> = OnceLock::new();

fn read_model() -> io::Result<Model> {
    let file = File::open(root().join("ritual-model.amr.gz"))?;
    let mut read = GzDecoder::new(file).take(64_000_000);
    let mut hdr = [0u8; 8];
    read.read_exact(&mut hdr)?;
    if &hdr[..4] != b"AMR1" {
        return Err(io::Error::other("model schema"));
    }
    let entries = u32::from_le_bytes(hdr[4..].try_into().unwrap());
    if entries > 5200 {
        return Err(io::Error::other("model too large"));
    }
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    for _ in 0..entries {
        let mut h = [0u8; 13];
        read.read_exact(&mut h)?;
        let (w, t) = (h[0] as usize, h[1] as usize);
        let plen = u16::from_le_bytes(h[3..5].try_into().unwrap()) as usize;
        if !(1..=2).contains(&w) || !(1..=4).contains(&t) || plen == 0 || plen > 400 {
            return Err(io::Error::other("invalid model entry"));
        }
        let mut name = vec![0; plen];
        read.read_exact(&mut name)?;
        let mut gray = vec![0; N];
        let mut edge = vec![0; N * 2];
        let mut mask = vec![0; N];
        let mut hue = vec![0; N * 3];
        read.read_exact(&mut gray)?;
        read.read_exact(&mut edge)?;
        read.read_exact(&mut mask)?;
        read.read_exact(&mut hue)?;
        groups.entry((w, t)).or_default().push(Template {
            n: String::from_utf8(name).map_err(io::Error::other)?,
            art: h[5..].try_into().unwrap(),
            trained: h[2] != 0,
            gray,
            edge: edge
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect(),
            mask,
            hue,
        });
    }
    Ok(Model(groups))
}
fn describe(s: &Shot, r: Rect) -> Option<([f32; N], [f32; N], [[f32; 3]; N])> {
    if r.x < 0
        || r.y < 0
        || r.w < 24
        || r.h < 48
        || r.x + r.w > s.width as i32
        || r.y + r.h > s.height as i32
    {
        return None;
    }
    let mut gray = [0.0f32; N];
    let mut hue = [[0.0f32; 3]; N];
    let mut edges = [0.0f32; N];
    for y in 0..H {
        for x in 0..W {
            let lx = r.x as f32 + x as f32 * r.w as f32 / W as f32;
            let ly = r.y as f32 + y as f32 * r.h as f32 / H as f32;
            let rx = r.x as f32 + (x + 1) as f32 * r.w as f32 / W as f32;
            let ry = r.y as f32 + (y + 1) as f32 * r.h as f32 / H as f32;
            let mut rgb = [0.0; 3];
            let mut mass = 0.0f32;
            for yy in ly.floor() as usize..(ry.ceil() as usize).min(s.height as usize) {
                for xx in lx.floor() as usize..(rx.ceil() as usize).min(s.width as usize) {
                    let weight = (rx.min((xx + 1) as f32) - lx.max(xx as f32))
                        * (ry.min((yy + 1) as f32) - ly.max(yy as f32));
                    if weight <= 0.0 {
                        continue;
                    }
                    let i = (xx + yy * s.width as usize) * 4;
                    for j in 0..3 {
                        rgb[j] += s.bgra[i + j] as f32 * weight
                    }
                    mass += weight;
                }
            }
            if mass == 0.0 {
                continue;
            }
            let i = x + y * W;
            let sum = rgb.iter().sum::<f32>();
            gray[i] = (rgb[0] * 0.114 + rgb[1] * 0.587 + rgb[2] * 0.299) / mass;
            if sum / mass >= 100.0 {
                hue[i] = rgb.map(|p| p / sum);
            }
        }
    }
    for y in 1..H - 1 {
        for x in 1..W - 1 {
            let i = x + y * W;
            let gx = gray[i - W + 1] - gray[i - W - 1]
                + 2.0 * (gray[i + 1] - gray[i - 1])
                + gray[i + W + 1]
                - gray[i + W - 1];
            let gy = gray[i + W - 1] - gray[i - W - 1]
                + 2.0 * (gray[i + W] - gray[i - W])
                + gray[i + W + 1]
                - gray[i - W + 1];
            edges[i] = gx.abs() + gy.abs();
        }
    }
    Some((gray, edges, hue))
}
#[derive(Default)]
struct Corr {
    n: f32,
    sa: f32,
    sb: f32,
    aa: f32,
    bb: f32,
    ab: f32,
}
impl Corr {
    fn push(&mut self, a: f32, b: f32, w: f32) {
        self.n += w;
        self.sa += a * w;
        self.sb += b * w;
        self.aa += a * a * w;
        self.bb += b * b * w;
        self.ab += a * b * w;
    }
    fn value(&self) -> f32 {
        if self.n < 8.0 {
            return -1.0;
        }
        let Self {
            n,
            sa,
            sb,
            aa,
            bb,
            ab,
        } = self;
        (ab - sa * sb / n) / ((aa - sa * sa / n) * (bb - sb * sb / n)).max(1.0).sqrt()
    }
}
fn compare(r: &Template, g: &[f32; N], e: &[f32; N], h: &[[f32; 3]; N]) -> f64 {
    let (mut gray, mut edge) = (Corr::default(), Corr::default());
    let (mut total, mut diff, mut sat) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..N {
        let m = r.mask[i] as f32 / 255.0;
        if m == 0.0 {
            continue;
        }
        gray.push(g[i], r.gray[i] as f32, m);
        edge.push(e[i], r.edge[i] as f32, m);
        let other = [
            r.hue[i * 3] as f32 / 255.0,
            r.hue[i * 3 + 1] as f32 / 255.0,
            r.hue[i * 3 + 2] as f32 / 255.0,
        ];
        if other.iter().sum::<f32>() < 0.5 || h[i].iter().sum::<f32>() < 0.5 {
            continue;
        }
        sat += h[i].iter().copied().fold(0.0, f32::max) - h[i].iter().copied().fold(1.0, f32::min);
        total += 1.0;
        for j in 0..3 {
            diff += (h[i][j] - other[j]).abs();
        }
    }
    let penalty = if total > 12.0 && sat / total > 0.1 {
        0.45 * diff / total
    } else {
        0.0
    };
    (0.70 * gray.value() + 0.30 * edge.value() - penalty) as f64
}
pub(crate) fn occupied(s: &Shot, r: Rect) -> bool {
    let (mut n, mut ground, mut bright) = (0, 0, 0);
    let x = (r.x + r.w / 10).max(0);
    let y = (r.y + r.h / 10).max(0);
    let end_x = (r.x + r.w * 9 / 10).min(s.width as i32);
    let end_y = (r.y + r.h * 9 / 10).min(s.height as i32);
    for y in (y..end_y).step_by(3) {
        for x in (x..end_x).step_by(3) {
            let i = (x as usize + y as usize * s.width as usize) * 4;
            let (b, g, r) = (s.bgra[i] as f32, s.bgra[i + 1] as f32, s.bgra[i + 2] as f32);
            if (b > r * 1.3 + 4.0 && b > g * 1.15 + 3.0)
                || (g > b * 1.3 + 4.0 && g > r * 1.3 + 4.0)
                || (r > b * 1.3 + 4.0 && r > g * 1.3 + 4.0)
            {
                ground += 1
            }
            if b.max(g).max(r) > 65.0 {
                bright += 1
            }
            n += 1;
        }
    }
    n > 0 && (ground * 100 > n * 14 || bright * 100 > n * 8)
}
struct Proposal {
    cell: Cell,
    col: usize,
    row: usize,
    w: usize,
    h: usize,
    rank: f64,
}
pub fn classify(s: &Shot, grid: crate::ritual::geometry::Grid) -> Option<Vec<Cell>> {
    let m = MODEL.get_or_init(|| read_model().ok()).as_ref()?;
    let mut occupied_map = [[false; 12]; 10];
    for row in 0..10 {
        for col in 0..12 {
            occupied_map[row][col] = grid.cell(col, row, 1, 1).is_some_and(|r| occupied(s, r));
        }
    }
    let mut proposed = Vec::new();
    for row in 0..10 {
        for col in 0..12 {
            if !occupied_map[row][col] {
                continue;
            }
            for (&(w, h), refs) in &m.0 {
                if col + w > 12
                    || row + h > 10
                    || !(row..row + h).all(|yy| (col..col + w).all(|xx| occupied_map[yy][xx]))
                {
                    continue;
                }
                let Some(rect) = grid.cell(col, row, w, h) else { continue; };
                let Some((g, e, colors)) = describe(s, rect) else {
                    continue;
                };
                let mut rank: Vec<_> = refs
                    .iter()
                    .filter_map(|r| {
                        let result = compare(r, &g, &e, &colors);
                        (!r.trained || result >= 0.86).then_some((result, r))
                    })
                    .collect();
                rank.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
                let Some(&(confidence, best)) = rank.first() else {
                    continue;
                };
                if confidence < 0.45 {
                    continue;
                }
                let art_margin = confidence
                    - rank
                        .iter()
                        .find(|(_, r)| r.art != best.art && r.n != best.n)
                        .map(|(v, _)| *v)
                        .unwrap_or(0.0);
                if w * h > 1 && (art_margin < 0.10 || confidence < 0.64) {
                    continue;
                }
                let margin = confidence
                    - rank
                        .iter()
                        .find(|(_, r)| r.n != best.n)
                        .map(|(v, _)| *v)
                        .unwrap_or(0.0);
                // A shared icon cannot certify one name, even when another trained
                // example was excluded by the confidence cut above.
                let shared_art = refs.iter().any(|r| r.art == best.art && r.n != best.n);
                let name = (!shared_art && margin >= 0.045 && confidence >= 0.45).then(|| best.n.clone());
                proposed.push(Proposal {
                    cell: Cell {
                        name,
                        rect,
                        confidence,
                    },
                    col,
                    row,
                    w,
                    h,
                    rank: confidence + (w * h - 1) as f64 * 0.02,
                });
            }
        }
    }
    let mut taken = [[false; 12]; 10];
    let mut picked = Vec::new();
    proposed.sort_unstable_by(|a, b| b.rank.total_cmp(&a.rank));
    for p in proposed {
        if (p.row..p.row + p.h).any(|y| (p.col..p.col + p.w).any(|x| taken[y][x])) {
            continue;
        }
        for y in p.row..p.row + p.h {
            for x in p.col..p.col + p.w {
                taken[y][x] = true
            }
        }
        picked.push(p.cell);
    }
    picked.sort_by_key(|c| (c.rect.y, c.rect.x));
    Some(picked)
}
