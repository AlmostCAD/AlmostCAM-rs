//! Neutral 2D geometry: points, lines, arcs and closed paths, in inches at full precision.
//! Rounding happens only when a file is written.

/// A point in the flat, inches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn moved(self, dx: f64, dy: f64) -> Self {
        Self::new(self.x + dx, self.y + dy)
    }
    pub fn dist(self, o: Pt) -> f64 {
        (o.x - self.x).hypot(o.y - self.y)
    }
}

/// A straight cut or mark from `a` to `b`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    pub a: Pt,
    pub b: Pt,
}

impl Line {
    pub const fn new(a: Pt, b: Pt) -> Self {
        Self { a, b }
    }
    pub fn length(&self) -> f64 {
        self.a.dist(self.b)
    }
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        Self::new(self.a.moved(dx, dy), self.b.moved(dx, dy))
    }
    pub fn reversed(&self) -> Self {
        Self::new(self.b, self.a)
    }
    pub fn bbox(&self) -> [f64; 4] {
        [self.a.x.min(self.b.x), self.a.y.min(self.b.y), self.a.x.max(self.b.x), self.a.y.max(self.b.y)]
    }
}

/// A true arc from `start_deg` to `end_deg` about `center`. `end > start` is a
/// counter-clockwise walk; swapped angles (negative sweep) are a clockwise walk of the
/// same curve. The sweep keeps its sign; the length is always positive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub center: Pt,
    pub radius: f64,
    pub start_deg: f64,
    pub end_deg: f64,
}

impl Arc {
    pub const fn new(center: Pt, radius: f64, start_deg: f64, end_deg: f64) -> Self {
        Self { center, radius, start_deg, end_deg }
    }
    pub fn sweep_deg(&self) -> f64 {
        self.end_deg - self.start_deg
    }
    pub fn length(&self) -> f64 {
        self.sweep_deg().to_radians().abs() * self.radius
    }
    pub fn point_at(&self, deg: f64) -> Pt {
        let r = deg.to_radians();
        Pt::new(self.center.x + self.radius * r.cos(), self.center.y + self.radius * r.sin())
    }
    pub fn start(&self) -> Pt {
        self.point_at(self.start_deg)
    }
    pub fn end(&self) -> Pt {
        self.point_at(self.end_deg)
    }
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        Self::new(self.center.moved(dx, dy), self.radius, self.start_deg, self.end_deg)
    }
    /// The same curve walked the other way.
    pub fn reversed(&self) -> Self {
        Self::new(self.center, self.radius, self.end_deg, self.start_deg)
    }
    /// The exact box: both ends plus every quadrant point the sweep passes.
    pub fn bbox(&self) -> [f64; 4] {
        let (lo, hi) = if self.start_deg <= self.end_deg {
            (self.start_deg, self.end_deg)
        } else {
            (self.end_deg, self.start_deg)
        };
        let mut angs = vec![self.start_deg, self.end_deg];
        if hi - lo >= 360.0 - 1e-9 {
            angs.extend([0.0, 90.0, 180.0, 270.0]);
        } else {
            let mut k = (lo / 90.0 - 1e-12).ceil();
            while k * 90.0 <= hi + 1e-12 {
                angs.push(k * 90.0);
                k += 1.0;
            }
        }
        let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for a in angs {
            let p = self.point_at(a);
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        b
    }
}

/// `x ** 2` as the Python engine computes it: the C library's `pow(x, 2)`, which is not
/// always the correctly rounded `x * x` (the compiler would turn a constant exponent into
/// a multiply, so the exponent is hidden from it).
pub fn py_sq(x: f64) -> f64 {
    x.powf(std::hint::black_box(2.0))
}

/// `math.hypot(x, y)` as the Python engine computes it (CPython's own compensated
/// vector norm, which is not always the C library's `hypot` in the last bit).
pub fn py_hypot(x: f64, y: f64) -> f64 {
    let v = [x.abs(), y.abs()];
    if v.iter().any(|c| c.is_nan()) {
        return if v.iter().any(|c| c.is_infinite()) { f64::INFINITY } else { f64::NAN };
    }
    let max = v[0].max(v[1]);
    if max.is_infinite() {
        return max;
    }
    if max == 0.0 {
        return 0.0;
    }
    if max < f64::MIN_POSITIVE {
        return f64::MIN_POSITIVE * py_hypot(v[0] / f64::MIN_POSITIVE, v[1] / f64::MIN_POSITIVE);
    }
    // frexp: max = m 2^e with 0.5 <= m < 1
    let e = max.log2().floor() as i32 + 1;
    let mut scale = 2f64.powi(-e);
    if max * scale >= 1.0 {
        scale /= 2.0;
    } else if max * scale < 0.5 {
        scale *= 2.0;
    }
    let (mut csum, mut frac1, mut frac2) = (1.0f64, 0.0f64, 0.0f64);
    let fast_sum = |a: f64, b: f64| {
        let x = a + b;
        let z = x - a;
        (x, b - z)
    };
    for c in v {
        let x = c * scale;
        let (hi, lo) = (x * x, square_error(x));
        let (shi, slo) = fast_sum(csum, hi);
        csum = shi;
        frac1 += lo;
        frac2 += slo;
    }
    let mut h = (csum - 1.0 + (frac1 + frac2)).sqrt();
    let (hi, lo) = (-h * h, -square_error(h));
    let (shi, slo) = fast_sum(csum, hi);
    csum = shi;
    frac1 += lo;
    frac2 += slo;
    let x = csum - 1.0 + (frac1 + frac2);
    h += x / (2.0 * h);
    h / scale
}

/// The rounding error of `x * x`: `x * x` = fl(x * x) + this, exactly (Dekker's product, the
/// same number a fused multiply-add gives, without leaning on the platform's `fma`).
fn square_error(x: f64) -> f64 {
    let p = x * x;
    let c = 134_217_729.0 * x; // 2^27 + 1
    let hi = c - (c - x);
    let lo = x - hi;
    ((hi * hi - p) + 2.0 * hi * lo) + lo * lo
}

/// One piece of a cut walk.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entity {
    Line(Line),
    Arc(Arc),
}

impl Entity {
    pub fn endpoints(&self) -> (Pt, Pt) {
        match self {
            Entity::Line(l) => (l.a, l.b),
            Entity::Arc(a) => (a.start(), a.end()),
        }
    }
    pub fn length(&self) -> f64 {
        match self {
            Entity::Line(l) => l.length(),
            Entity::Arc(a) => a.length(),
        }
    }
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        match self {
            Entity::Line(l) => Entity::Line(l.moved(dx, dy)),
            Entity::Arc(a) => Entity::Arc(a.moved(dx, dy)),
        }
    }
    pub fn reversed(&self) -> Self {
        match self {
            Entity::Line(l) => Entity::Line(l.reversed()),
            Entity::Arc(a) => Entity::Arc(a.reversed()),
        }
    }
    pub fn bbox(&self) -> [f64; 4] {
        match self {
            Entity::Line(l) => l.bbox(),
            Entity::Arc(a) => a.bbox(),
        }
    }
}

impl From<Line> for Entity {
    fn from(l: Line) -> Self {
        Entity::Line(l)
    }
}
impl From<Arc> for Entity {
    fn from(a: Arc) -> Self {
        Entity::Arc(a)
    }
}

/// An ordered run of entities; `closed` means the last end meets the first start.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub entities: Vec<Entity>,
    pub closed: bool,
}

impl Path {
    pub fn new(entities: Vec<Entity>, closed: bool) -> Self {
        Self { entities, closed }
    }
    /// A closed polygon through `pts` (consecutive coincident points dropped).
    pub fn polygon(pts: &[Pt]) -> Self {
        let n = pts.len();
        let mut ents = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            if a.dist(b) > 1e-9 {
                ents.push(Entity::Line(Line::new(a, b)));
            }
        }
        Self::new(ents, true)
    }
    pub fn rect(x0: f64, y0: f64, w: f64, h: f64) -> Self {
        let (a, b, c, d) = (Pt::new(x0, y0), Pt::new(x0 + w, y0), Pt::new(x0 + w, y0 + h), Pt::new(x0, y0 + h));
        Self::new(
            vec![Line::new(a, b).into(), Line::new(b, c).into(), Line::new(c, d).into(), Line::new(d, a).into()],
            true,
        )
    }
    pub fn length(&self) -> f64 {
        self.entities.iter().map(Entity::length).sum()
    }
    pub fn moved(&self, dx: f64, dy: f64) -> Self {
        Self::new(self.entities.iter().map(|e| e.moved(dx, dy)).collect(), self.closed)
    }
    pub fn bbox(&self) -> [f64; 4] {
        bbox_of(&self.entities)
    }
    /// Moved so its box starts at (0, 0).
    pub fn normalized(&self) -> Self {
        let b = self.bbox();
        self.moved(-b[0], -b[1])
    }
    /// The largest gap between one entity's end and the next one's start (0 = clean).
    pub fn continuity_error(&self) -> f64 {
        let n = self.entities.len();
        let last = if self.closed { n } else { n.saturating_sub(1) };
        let mut worst: f64 = 0.0;
        for i in 0..last {
            let (_, end) = self.entities[i].endpoints();
            let (start, _) = self.entities[(i + 1) % n].endpoints();
            worst = worst.max(end.dist(start));
        }
        worst
    }
    /// Shoelace area over a polyline of the walk (arcs at 256 chords a turn); CCW is positive.
    pub fn signed_area(&self) -> f64 {
        let mut pts = polyline_points(&self.entities, 256);
        if self.closed && !pts.is_empty() && pts[0] != pts[pts.len() - 1] {
            pts.push(pts[0]);
        }
        let mut s = 0.0;
        for w in pts.windows(2) {
            s += w[0].x * w[1].y - w[1].x * w[0].y;
        }
        s / 2.0
    }
}

/// The walk as points, each arc as `arc_segments` chords a full turn (at least two).
pub fn polyline_points(entities: &[Entity], arc_segments: usize) -> Vec<Pt> {
    let mut pts: Vec<Pt> = Vec::new();
    for e in entities {
        match e {
            Entity::Line(l) => {
                if pts.is_empty() {
                    pts.push(l.a);
                }
                pts.push(l.b);
            }
            Entity::Arc(a) => {
                let n = ((arc_segments as f64 * a.sweep_deg().abs() / 360.0) as usize).max(2);
                for i in 0..=n {
                    if i == 0 && !pts.is_empty() {
                        continue;
                    }
                    pts.push(a.point_at(a.start_deg + a.sweep_deg() * i as f64 / n as f64));
                }
            }
        }
    }
    pts
}

pub fn bbox_of(entities: &[Entity]) -> [f64; 4] {
    if entities.is_empty() {
        return [0.0; 4];
    }
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for e in entities {
        let c = e.bbox();
        b = [b[0].min(c[0]), b[1].min(c[1]), b[2].max(c[2]), b[3].max(c[3])];
    }
    b
}

/// A cut walk without its points: a line whose ends coincide, or an arc that sweeps
/// nothing, is where a leg came out zero long - not a cut. Dropping it keeps the walk
/// continuous because its two ends are the same point.
pub fn cut_entities(entities: Vec<Entity>) -> Vec<Entity> {
    entities
        .into_iter()
        .filter(|e| match e {
            Entity::Line(l) => l.length() > 1e-9,
            Entity::Arc(a) => a.radius > 0.0 && a.length() > 1e-9,
        })
        .collect()
}

/// The path's entities wound `dir` ("cw" / "ccw"; anything else as they are).
pub fn oriented_entities(path: &Path, dir: &str) -> Vec<Entity> {
    let ents = path.entities.clone();
    if path.closed && matches!(dir, "cw" | "ccw") && !ents.is_empty() {
        let want_ccw = dir == "ccw";
        if (path.signed_area() > 0.0) != want_ccw {
            return ents.iter().rev().map(Entity::reversed).collect();
        }
    }
    ents
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_square_error_is_the_fused_multiply_adds() {
        let mut s: u64 = 0x9e37_79b9_7f4a_7c15;
        for _ in 0..200_000 {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let x = 0.5 + (s >> 11) as f64 / (1u64 << 54) as f64; // [0.5, 1): py_hypot's scaled values
            assert_eq!(square_error(x).to_bits(), x.mul_add(x, -(x * x)).to_bits(), "{x}");
            let h = 1.0 + (x - 0.75) * 1e-3; // near 1: the correction step's
            assert_eq!((-square_error(h)).to_bits(), (-h).mul_add(h, h * h).to_bits(), "{h}");
        }
    }

    #[test]
    fn arc_box_takes_the_quadrant_point_it_passes() {
        let a = Arc::new(Pt::new(0.0, 0.0), 2.0, 30.0, 120.0);
        let b = a.bbox();
        assert!((b[3] - 2.0).abs() < 1e-12, "top of the arc is the 90 degree point");
        assert!(b[0] < 0.0 && b[2] > 1.7);
    }

    #[test]
    fn a_square_walked_counter_clockwise_has_positive_area() {
        let p = Path::rect(0.0, 0.0, 3.0, 2.0);
        assert!((p.signed_area() - 6.0).abs() < 1e-12);
        assert_eq!(p.continuity_error(), 0.0);
    }

    #[test]
    fn points_are_dropped_from_a_cut() {
        let p = Pt::new(1.0, 1.0);
        let ents = cut_entities(vec![Line::new(p, p).into(), Line::new(p, Pt::new(2.0, 1.0)).into()]);
        assert_eq!(ents.len(), 1);
    }
}
