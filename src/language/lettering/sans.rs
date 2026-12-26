//! Original proportional grotesque. Capitals are 1000 units tall. Every
//! outline is drawn from its stem, so one drawing covers all weights.
//! Loops run outer first, then counters. Islands never touch. Each path is
//! kept on a few long lines, as its shape reads best in one view.
#![cfg_attr(rustfmt, rustfmt::skip)]
type Point = [f64; 2];
pub(super) type Island = Vec<Vec<Point>>;

pub(super) struct Glyph {
    /// Space before the ink, width of the ink and space after it.
    pub bearing: [f64; 3],
    pub islands: Vec<Island>,
}

/// Cap height, height of a lowercase x and depth of a descender.
const CAP: f64 = 1000.;
const LOW: f64 = 728.;
const DROP: f64 = -290.;

struct Path {
    at: Point,
    points: Vec<Point>,
    /// Largest distance between a curve and its chords.
    fine: f64,
}
impl Path {
    fn l(mut self, x: f64, y: f64) -> Self {
        self.at = [x, y];
        self.points.push(self.at);
        self
    }
    fn c(mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) -> Self {
        let p = [self.at, [x1, y1], [x2, y2], [x, y]];
        // The second differences bound how far a cubic leaves its chord.
        let bend = |i: usize, k: usize| p[i][k] - 2. * p[i + 1][k] + p[i + 2][k];
        let most = (0..2)
            .map(|i| (bend(i, 0) * bend(i, 0) + bend(i, 1) * bend(i, 1)).sqrt())
            .fold(0., f64::max);
        let n = (0.75 * most / self.fine).sqrt().ceil().clamp(2., 24.) as usize;
        for i in 1..=n {
            let t = i as f64 / n as f64;
            let u = 1. - t;
            self.points.push([0, 1].map(|k| {
                u * u * u * p[0][k]
                    + 3. * u * u * t * p[1][k]
                    + 3. * u * t * t * p[2][k]
                    + t * t * t * p[3][k]
            }));
        }
        self.at = [x, y];
        self
    }
    /// A quarter turn that would meet at the corner `cx, cy`.
    fn r(self, cx: f64, cy: f64, x: f64, y: f64) -> Self {
        const K: f64 = 0.565;
        let [a, b] = self.at;
        self.c(a + K * (cx - a), b + K * (cy - b), x + K * (cx - x), y + K * (cy - y), x, y)
    }
    /// A turn near the corner `cx, cy`. `a` and `b` are how far its two
    /// handles reach towards that corner, so it keeps its shape in any weight.
    fn q(self, a: f64, b: f64, cx: f64, cy: f64, x: f64, y: f64) -> Self {
        let [u, v] = self.at;
        self.c(u + a * (cx - u), v + a * (cy - v), x + b * (cx - x), y + b * (cy - y), x, y)
    }
}
/// Where the line through a and b meets the line through c and d.
fn cross(a: Point, b: Point, c: Point, d: Point) -> Point {
    let (ux, uy, vx, vy) = (b[0] - a[0], b[1] - a[1], d[0] - c[0], d[1] - c[1]);
    let t = ((c[0] - a[0]) * vy - (c[1] - a[1]) * vx) / (ux * vy - uy * vx);
    [a[0] + t * ux, a[1] + t * uy]
}
fn level(a: Point, b: Point, y: f64) -> Point {
    cross(a, b, [0., y], [1., y])
}
fn upright(a: Point, b: Point, x: f64) -> Point {
    cross(a, b, [x, 0.], [x, 1.])
}
fn block(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Point> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn mirror(mut islands: Vec<Island>, width: f64) -> Vec<Island> {
    for p in islands.iter_mut().flatten().flatten() {
        p[0] = width - p[0];
    }
    islands
}
fn turn(mut islands: Vec<Island>, width: f64, height: f64) -> Vec<Island> {
    for p in islands.iter_mut().flatten().flatten() {
        *p = [width - p[0], height - p[1]];
    }
    islands
}

/// Space to add between two neighbours. Slanted and overhanging letters
/// would otherwise leave holes in a word.
pub(super) fn kern(left: char, right: char) -> f64 {
    let round = matches!(right, 'a' | 'c' | 'd' | 'e' | 'g' | 'o' | 'q' | 's');
    match (left, right) {
        ('T', _) if round => -140.,
        ('T', 'm' | 'n' | 'p' | 'r' | 'u' | 'v' | 'w' | 'x' | 'y' | 'z') => -110.,
        ('Y', _) if round => -115.,
        ('Y', 'm' | 'n' | 'p' | 'r' | 'u') => -80.,
        ('V', _) if round => -70.,
        ('W', _) if round => -40.,
        ('F' | 'P', _) if round => -30.,
        ('T' | 'Y' | 'V' | 'P' | 'F', '.' | ',') => -130.,
        ('W' | 'v' | 'w' | 'y' | 'r', '.' | ',') => -75.,
        ('T', '-' | '–' | '—') | ('L', 'T' | 'Y') => -130.,
        ('A', 'T' | 'Y') | ('T' | 'Y', 'A') | ('L', 'V') | ('P' | 'F', 'A') => -105.,
        ('A', 'V') | ('V', 'A') | ('Y', '-') => -90.,
        ('A', 'W') | ('W', 'A') | ('L', 'W') => -60.,
        ('L' | 'A', 'y' | 'v') | ('R', 'T' | 'V' | 'Y') | ('K', 'O' | 'C' | 'G') => -35.,
        ('k' | 'v' | 'w' | 'x' | 'y', _) if round => -22.,
        ('1', '1') => -90.,
        ('(' | '[' | '{' | '_', 'j') => 60.,
        ('r', 'f' | 't' | 'v' | 'w' | 'x' | 'y') => 24.,
        _ => 0.,
    }
}

/// Draw one character. `weight` follows the usual 300 to 700 scale and
/// `fine` is the chord tolerance in the same units as the outlines.
pub(super) fn glyph(ch: char, weight: f64, fine: f64) -> Option<Glyph> {
    let g = (weight - 400.) / 300.;
    // Lowercase stem, capital stem, level stroke and growth in width.
    let s = 117. + 76. * g;
    let c = 131. + 82. * g;
    let t = 106. + 56. * g;
    let w = 76. * g;
    let dot = 1.13 * c;
    let at = |x: f64, y: f64| Path { at: [x, y], points: vec![[x, y]], fine };
    let oval = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let (x, y) = ((x0 + x1) / 2., (y0 + y1) / 2.);
        at(x, y0).r(x1, y0, x1, y).r(x1, y1, x, y1).r(x0, y1, x0, y).r(x0, y0, x, y0).points
    };
    // A straight-sided letter such as v or W, drawn at any height.
    let vee = |wide: f64, h: f64, a: f64, tip: f64| {
        let m = wide / 2.;
        let inner = upright([a, h], [m - tip + a, 0.], m);
        vec![[m - tip, 0.], [m + tip, 0.], [wide, h], [wide - a, h], inner, [a, h], [0., h]]
    };
    let double = |wide: f64, h: f64, a: f64, tip: f64| {
        let (m, x) = (wide / 2., wide * 0.268);
        let flip = |p: Point| [wide - p[0], p[1]];
        let notch = upright([x + tip, 0.], [m - tip + a, h], m);
        let crotch = cross([a, h], [x - tip + a, 0.], [m - tip, h], [x + tip - a, 0.]);
        vec![
            [x - tip, 0.], [x + tip, 0.], notch, flip([x + tip, 0.]), flip([x - tip, 0.]),
            [wide, h], [wide - a, h], flip(crotch), [m + tip, h], [m - tip, h], crotch, [a, h], [0., h],
        ]
    };
    let ex = |wide: f64, h: f64, a: f64| {
        let e = wide * 0.025;
        let (up, up2) = ([[0., 0.], [wide - e - a, h]], [[a, 0.], [wide - e, h]]);
        let (down, down2) = ([[wide - a, 0.], [e, h]], [[wide, 0.], [e + a, h]]);
        let x = |p: [Point; 2], q: [Point; 2]| cross(p[0], p[1], q[0], q[1]);
        vec![
            up[0], up2[0], x(up2, down), down[0], down2[0], x(up2, down2), up2[1], up[1],
            x(up, down2), down2[1], down[1], x(up, down),
        ]
    };
    let zed = |wide: f64, h: f64, a: f64, t: f64| {
        let e = wide * 0.03;
        vec![
            [0., 0.], [wide, 0.], [wide, t], [a, t], [wide, h - t * 0.98], [wide, h], [e, h],
            [e, h - t], [wide - a, h - t], [0., t * 0.98],
        ]
    };
    let kay = |wide: f64, h: f64, a: f64, foot: f64, arm: f64, rise: f64, leg: f64| {
        // The arm runs into the stem. The leg grows out of the arm.
        let low = [[arm + foot, h], [arm + foot - h / rise, 0.]];
        let high = [[arm, h], [arm - h / rise, 0.]];
        let left = [[wide - foot, 0.], [wide - foot - h / leg, h]];
        let right = [[wide, 0.], [wide - h / leg, h]];
        vec![
            [0., 0.], [a, 0.], upright(low[0], low[1], a), cross(low[0], low[1], left[0], left[1]),
            left[0], right[0], cross(low[0], low[1], right[0], right[1]), low[0], high[0],
            upright(high[0], high[1], a), [a, CAP], [0., CAP],
        ]
    };
    // Lowercase bowls against a stem on the left. b keeps the ascender, p
    // the descender.
    let bowl = 640. + 0.7 * w;
    let ease = 0.24 * (345. - s);
    let hole = || oval(s, t - 20., bowl - s, 748. - t);
    let bee = || {
        vec![vec![
            at(0., 0.).l(s - 5., 0.).l(s - 5., 98.).c(s - 5. + ease, 18., 250., -20., 345., -20.)
                .r(bowl, -20., bowl, 364.).r(bowl, 748., 345., 748.).c(252., 748., s + ease, 712., s, 634.)
                .l(s, CAP).l(0., CAP).points,
            hole(),
        ]]
    };
    let pee = || {
        vec![vec![
            at(0., DROP).l(s, DROP).l(s, 94.).c(s + ease, 16., 252., -20., 345., -20.)
                .r(bowl, -20., bowl, 364.).r(bowl, 748., 345., 748.).c(250., 748., s - 5. + ease, 710., s - 5., 630.)
                .l(s - 5., LOW).l(0., LOW).points,
            hole(),
        ]]
    };
    let arch = 593. + 0.75 * w;
    let enn = |top: f64| {
        let join = if top > LOW { s } else { s - 5. };
        vec![vec![at(0., 0.).l(s, 0.).l(s, 415.).r(s, 748. - t, 308. + 0.2 * w, 748. - t)
            .r(arch - s, 748. - t, arch - s, 488.).l(arch - s, 0.).l(arch, 0.).l(arch, 500.)
            .r(arch, 748., 358. + 0.4 * w, 748.).c(255. + 0.4 * w, 748., 175. + 0.5 * w, 705., join, 618.)
            .l(join, top).l(0., top).points]]
    };
    let six = || {
        let wide = 675. + 0.3 * w;
        vec![vec![
            at(342., -25.).c(546., -25., wide, 118., wide, 318.).c(wide, 514., 552., 648., 372., 648.)
                .q(0.42, 0.64, 85. + 0.78 * c, 648., c + 3., 538.).q(0.62, 0.62, c + 6., 1005. - t, 357., 1005. - t)
                .q(0.61, 0.66, 505. - 0.8 * w, 1005. - t, 526. - 0.8 * w, 748.).l(526. - 0.8 * w + 0.94 * c, 748.)
                .c(634., 908., 522., 1005., 360., 1005.).c(128., 1005., 0., 812., 0., 478.)
                .c(0., 158., 118., -25., 342., -25.).points,
            oval(c + 6., t - 25., wide - c, 648. - t),
        ]]
    };
    // One spine serves S and the dollar sign. `stub` widens its top and
    // bottom into the ends of a bar.
    let ess = |wide: f64, stub: Option<f64>| {
        let m = wide / 2.;
        let x = |v: f64| v * wide / 795.;
        let (lo, hi) = (-27., 1027.);
        let k = stub.unwrap_or(0.);
        let mut p = at(0., 322.).c(6., 102., x(160.), lo, m - k, lo);
        if stub.is_some() {
            p = p.l(m - k, lo - 95.).l(m + k, lo - 95.).l(m + k, lo);
        }
        p = p.c(x(650.), lo, wide, 86., wide, 282.).c(wide, 432., x(706.), 516., x(536.), 556.)
            .c(x(452.), 576., x(366.), 594., x(300.), 612.).c(x(196.), 640., x(18.) + c, 672., x(18.) + c, 754.)
            .q(0.65, 0.51, x(18.) + c, hi - t, m - 6., hi - t)
            .q(0.62, 0.65, x(770.) - c, hi - t, x(774.) - c, 712.).l(x(774.), 712.)
            .c(x(766.), 910., x(620.), hi, m + k, hi);
        if stub.is_some() {
            p = p.l(m + k, hi + 95.).l(m - k, hi + 95.).l(m - k, hi);
        }
        p.c(x(168.), hi, x(18.), 906., x(18.), 738.).c(x(18.), 594., x(104.), 512., x(262.), 474.)
            .c(x(340.), 455., x(430.), 438., x(500.), 418.).c(x(606.), 388., wide - c, 356., wide - c, 268.)
            .q(0.62, 0.53, wide - c, t + lo, m + 4., t + lo).q(0.62, 0.66, c + 6., t + lo, c, 322.).points
    };
    let cap = |left: f64, ink: f64, right: f64, islands: Vec<Island>| (left, ink, right, islands);
    let one = |p: Vec<Point>| vec![vec![p]];
    let (left, ink, right, islands) = match ch {
        'A' => {
            let (m, a, tip) = (446. + 0.35 * w, 1.07 * c, 0.58 * c);
            let wide = 2. * m;
            let edge = [[a, 0.], [m - tip + a, CAP]];
            let (low, high) = (level(edge[0], edge[1], 268.), level(edge[0], edge[1], 268. + t));
            let flip = |p: Point| [wide - p[0], p[1]];
            cap(20., wide, 20., vec![vec![
                vec![[0., 0.], [a, 0.], low, flip(low), [wide - a, 0.], [wide, 0.], [m + tip, CAP], [m - tip, CAP]],
                vec![high, flip(high), upright(edge[0], edge[1], m)],
            ]])
        }
        'B' => {
            let (wide, mid) = (770. + 0.4 * w, 520.);
            let up = wide - 34.;
            cap(108., wide, 54., vec![vec![
                at(0., 0.).l(440., 0.).r(wide, 0., wide, 284.).c(wide, 408., wide - 62., 494., wide - 168., 528.)
                    .c(up - 62., 566., up, 642., up, 742.).r(up, CAP, 428., CAP).l(0., CAP).points,
                at(c, t).l(432., t).r(wide - c, t, wide - c, 0.5 * (t + mid - 0.5 * t))
                    .r(wide - c, mid - 0.5 * t, 432., mid - 0.5 * t).l(c, mid - 0.5 * t).points,
                at(c, mid + 0.5 * t).l(420., mid + 0.5 * t).r(up - c, mid + 0.5 * t, up - c, 0.5 * (mid + CAP - 0.5 * t))
                    .r(up - c, CAP - t, 420., CAP - t).l(c, CAP - t).points,
            ]])
        }
        'C' => {
            let wide = 887. + 0.4 * w;
            cap(61., wide, 52., one(at(458., -27.).c(700., -27., wide - 22., 122., wide, 368.).l(wide - c, 368.)
                .q(0.62, 0.57, wide - c - 14., t - 27., 460., t - 27.).r(c, t - 27., c, 500.).r(c, 1027. - t, 460., 1027. - t)
                .q(0.6, 0.7, wide - c - 60., 1027. - t, wide - c - 20., 694.).l(wide - 20., 694.)
                .c(wide - 46., 898., 690., 1027., 460., 1027.).r(0., 1027., 0., 500.).r(0., -27., 458., -27.).points))
        }
        'D' => {
            let wide = 826. + 0.4 * w;
            cap(113., wide, 62., vec![vec![
                at(0., 0.).l(356., 0.).r(wide, 0., wide, 500.).r(wide, CAP, 356., CAP).l(0., CAP).points,
                at(c, t).l(346., t).r(wide - c, t, wide - c, 500.).r(wide - c, CAP - t, 346., CAP - t).l(c, CAP - t).points,
            ]])
        }
        'E' => cap(120., 738., 56., one(vec![
            [0., 0.], [738., 0.], [738., t], [c, t], [c, 522. - 0.5 * t], [688., 522. - 0.5 * t], [688., 522. + 0.5 * t],
            [c, 522. + 0.5 * t], [c, CAP - t], [722., CAP - t], [722., CAP], [0., CAP],
        ])),
        'F' => cap(120., 692., 34., one(vec![
            [0., 0.], [c, 0.], [c, 498. - 0.5 * t], [634., 498. - 0.5 * t], [634., 498. + 0.5 * t],
            [c, 498. + 0.5 * t], [c, CAP - t], [692., CAP - t], [692., CAP], [0., CAP],
        ])),
        'G' => {
            let wide = 914. + 0.35 * w;
            let spur = wide - 0.66 * c;
            cap(62., wide, 98., one(at(spur, 0.).l(wide, 0.).l(wide, 528.).l(506., 528.).l(506., 528. - t).l(wide - 0.97 * c, 528. - t)
                .q(0.61, 0.6, wide - c - 14., t - 27., 480., t - 27.).r(c, t - 27., c, 500.).r(c, 1027. - t, 478., 1027. - t)
                .q(0.58, 0.74, 735. - 0.8 * w, 1027. - t, 762. - 0.8 * w, 716.).l(762. - 0.8 * w + c, 716.)
                .c(864., 908., 706., 1027., 478., 1027.).r(0., 1027., 0., 500.).r(0., -27., 458., -27.)
                .c(616., -27., 738., 34., spur - 14., 142.).points))
        }
        'H' => {
            let wide = 793. + 0.4 * w;
            cap(107., wide, 107., one(vec![
                [0., 0.], [c, 0.], [c, 520. - 0.5 * t], [wide - c, 520. - 0.5 * t], [wide - c, 0.], [wide, 0.], [wide, CAP],
                [wide - c, CAP], [wide - c, 520. + 0.5 * t], [c, 520. + 0.5 * t], [c, CAP], [0., CAP],
            ]))
        }
        'I' => cap(127., c, 127., one(block(0., 0., c, CAP))),
        'J' => {
            let wide = 572. + 0.4 * w;
            cap(24., wide, 100., one(at(0., 330.).c(-4., 96., 92., -27., 286., -27.).r(wide, -27., wide, 292.).l(wide, CAP)
                .l(wide - c, CAP).l(wide - c, 296.).q(0.69, 0.66, wide - c, t - 27., 287., t - 27.)
                .q(0.7, 0.68, 0.96 * c, t - 27., 0.96 * c, 330.).points))
        }
        'K' => {
            let wide = 817. + 0.3 * w;
            cap(106., wide, 6., one(kay(wide, CAP, c, 1.3 * c, wide - 34. - 1.3 * c, 1.06, 1.42)))
        }
        'L' => cap(106., 642., 30., one(vec![[0., 0.], [642., 0.], [642., t], [c, t], [c, CAP], [0., CAP]])),
        'M' => {
            let (wide, a) = (958. + 0.5 * w, 0.95 * c);
            let (m, d, b) = (wide / 2., 1.05 * c, 0.5 * c);
            let high = [[1.42 * c, CAP], [m - b + d, 0.]];
            let low = high.map(|[x, y]| [x - d, y]);
            let (dip, neck) = (upright(high[0], high[1], m), upright(low[0], low[1], a));
            cap(102., wide, 102., one(vec![
                [0., 0.], [a, 0.], neck, [m - b, 0.], [m + b, 0.], [wide - a, neck[1]], [wide - a, 0.], [wide, 0.],
                [wide, CAP], [wide - high[0][0], CAP], dip, high[0], [0., CAP],
            ]))
        }
        'N' => {
            let (wide, a, e) = (793. + 0.4 * w, 0.96 * c, 1.16 * c);
            let d = 1.3 * c;
            let low = upright([e - d, CAP], [wide - e, 0.], a);
            cap(106., wide, 106., one(vec![
                [0., 0.], [a, 0.], low, [wide - e, 0.], [wide, 0.], [wide, CAP], [wide - a, CAP],
                [wide - low[0], CAP - low[1]], [e, CAP], [0., CAP],
            ]))
        }
        'O' => {
            let wide = 975. + 0.3 * w;
            cap(54., wide, 54., vec![vec![oval(0., -27., wide, 1027.), oval(c, t - 27., wide - c, 1027. - t)]])
        }
        'P' => {
            let (wide, y) = (747. + 0.35 * w, 402.);
            cap(120., wide, 56., vec![vec![
                at(0., 0.).l(c, 0.).l(c, y).l(446., y).r(wide, y, wide, 701.).r(wide, CAP, 446., CAP).l(0., CAP).points,
                at(c, y + t).l(438., y + t).r(wide - c, y + t, wide - c, 701.).r(wide - c, CAP - t, 438., CAP - t).l(c, CAP - t).points,
            ]])
        }
        'Q' => {
            let wide = 975. + 0.3 * w;
            let m = wide / 2.;
            // The tail crosses the lower right of the ring.
            let d = [0.79, -0.613];
            let n = [0.613 * 0.47 * c, 0.79 * 0.47 * c];
            let (root, tip) = ([m + 88., 204.], [m + 88. + 412. * d[0], 204. + 412. * d[1]]);
            let low = [[root[0] - n[0], root[1] - n[1]], [tip[0] - n[0], tip[1] - n[1]]];
            let high = [[root[0] + n[0], root[1] + n[1]], [tip[0] + n[0], tip[1] + n[1]]];
            let splice = |ring: Vec<Point>, out: bool| {
                let side = |e: [Point; 2], p: Point| (e[1][0] - e[0][0]) * (p[1] - e[0][1]) - (e[1][1] - e[0][1]) * (p[0] - e[0][0]);
                let mut points = vec![];
                for (i, &p) in ring.iter().enumerate() {
                    let q = ring[(i + 1) % ring.len()];
                    let right = p[0] > m - 1. && p[1] < 500.;
                    if !(right && side(low, p) > 0. && side(high, p) < 0.) {
                        points.push(p);
                    }
                    if right && side(low, p) <= 0. && side(low, q) > 0. {
                        points.push(cross(low[0], low[1], p, q));
                        points.extend(if out { [low[1], high[1]] } else { [low[0], high[0]] });
                    }
                    if right && side(high, p) < 0. && side(high, q) >= 0. {
                        points.push(cross(high[0], high[1], p, q));
                    }
                }
                points
            };
            cap(54., wide, 54., vec![vec![
                splice(oval(0., -27., wide, 1027.), true), splice(oval(c, t - 27., wide - c, 1027. - t), false),
            ]])
        }
        'R' => {
            let (wide, y) = (816. + 0.4 * w, 432.);
            let (up, leg) = (wide - 40., wide - 78.);
            cap(120., wide, 38., vec![vec![
                at(0., 0.).l(c, 0.).l(c, y).l(446., y).c(558., y, leg - 1.08 * c, 384., leg - 1.05 * c, 262.)
                    .c(leg - 1.04 * c, 138., leg - 1.02 * c, 60., leg - 0.72 * c, 0.).l(wide, 0.).l(wide, 30.)
                    .c(leg + 26., 66., leg + 12., 138., leg + 6., 272.).c(leg, 392., leg - 44., 456., leg - 128., 488.)
                    .c(up - 70., 524., up, 610., up, 724.).r(up, CAP, 456., CAP).l(0., CAP).points,
                at(c, y + t).l(450., y + t).r(up - c, y + t, up - c, 0.5 * (y + CAP)).r(up - c, CAP - t, 450., CAP - t).l(c, CAP - t).points,
            ]])
        }
        'S' => {
            let wide = 795. + 0.35 * w;
            cap(62., wide, 60., one(ess(wide, None)))
        }
        'T' => {
            let (m, h) = (406., 0.5 * c);
            cap(22., 812., 22., one(vec![
                [m - h, 0.], [m + h, 0.], [m + h, CAP - t], [812., CAP - t], [812., CAP], [0., CAP], [0., CAP - t], [m - h, CAP - t],
            ]))
        }
        'U' => {
            let wide = 787. + 0.4 * w;
            let m = wide / 2.;
            cap(108., wide, 108., one(at(0., 342.).c(0., 96., 142., -27., m, -27.).c(wide - 142., -27., wide, 96., wide, 342.)
                .l(wide, CAP).l(wide - c, CAP).l(wide - c, 350.).q(0.64, 0.54, wide - c, t - 27., m, t - 27.)
                .q(0.54, 0.64, c, t - 27., c, 350.).l(c, CAP).l(0., CAP).points))
        }
        'V' => cap(24., 873. + 0.6 * w, 24., one(vee(873. + 0.6 * w, CAP, 1.09 * c, 0.56 * c))),
        'W' => cap(22., 1270. + 0.9 * w, 22., one(double(1270. + 0.9 * w, CAP, 1.05 * c, 0.53 * c))),
        'X' => cap(24., 876. + 0.4 * w, 24., one(ex(876. + 0.4 * w, CAP, 1.23 * c))),
        'Y' => {
            let (m, a, h, y) = (445. + 0.3 * w, 1.18 * c, 0.5 * c, 392.);
            let inner = upright([a, CAP], [m - h + a, y], m);
            cap(20., 2. * m, 20., one(vec![
                [m - h, 0.], [m + h, 0.], [m + h, y], [2. * m, CAP], [2. * m - a, CAP], inner, [a, CAP], [0., CAP], [m - h, y],
            ]))
        }
        'Z' => cap(34., 787., 34., one(zed(787., CAP, 1.34 * c, t))),
        'a' => {
            let (r, k) = (592. + 0.55 * w, 0.92 * t);
            let q = r - s;
            cap(50., r + 86., 26., vec![vec![
                at(238., -20.).c(336., -20., 418., 14., q + 14., 96.).c(q + 20., 20., r - 54., -20., r + 14., -20.)
                    .c(r + 44., -20., r + 66., -16., r + 86., -9.).l(r + 86., -9. + 0.75 * k).c(r + 40., 56., r, 66., r, 124.).l(r, 524.)
                    .c(r, 676., 486. + 0.4 * w, 748., 318., 748.).c(144., 748., 36., 664., 28., 512.).l(28. + 0.96 * s, 512.)
                    .q(0.68, 0.6, 34. + 0.96 * s, 748. - k, 314., 748. - k).q(0.65, 0.64, q, 748. - k, q, 522.)
                    .c(q, 474., q - 30., 456., q - 84., 448.).c(q - 140., 440., 280., 432., 218., 420.)
                    .c(76., 392., 0., 316., 0., 194.).c(0., 62., 92., -20., 238., -20.).points,
                at(262., k - 24.).q(0.57, 0.55, q, k - 24., q, 250.).l(q, 382. - 0.2 * w).c(444., 358. - 0.2 * w, 392., 352. - 0.2 * w, 322., 341. - 0.2 * w)
                    .c(182., 319. - 0.2 * w, s + 4., 286. - 0.1 * w, s + 4., 197.).q(0.66, 0.66, s + 4., k - 24., 262., k - 24.).points,
            ]])
        }
        'b' => cap(81., bowl, 52., bee()),
        'c' => {
            let wide = 623. + 0.4 * w;
            cap(48., wide, 30., one(at(322., -20.).c(488., -20., wide - 16., 86., wide, 262.).l(wide - 0.97 * s, 262.)
                .q(0.65, 0.62, wide - s - 14., t - 20., 324., t - 20.).r(s, t - 20., s, 364.).r(s, 748. - t, 324., 748. - t)
                .q(0.61, 0.65, wide - s - 28., 748. - t, wide - 0.97 * s - 8., 482.).l(wide - 8., 482.)
                .c(wide - 26., 642., 486., 748., 324., 748.).r(0., 748., 0., 364.).r(0., -20., 322., -20.).points))
        }
        'd' => cap(52., bowl, 81., mirror(bee(), bowl)),
        'e' => {
            let (wide, y, k) = (663. + 0.5 * w, 322., 0.88 * t);
            cap(48., wide, 48., vec![vec![
                at(338., -20.).c(498., -20., wide - 48., 66., wide - 18., 216.).l(wide - 18. - 0.98 * s, 216.)
                    .q(0.66, 0.61, wide - s - 44., t - 20., 340., t - 20.).q(0.61, 0.66, s + 6., t - 20., s + 1., y).l(wide, y).l(wide, 372.)
                    .c(wide, 606., 544. + 0.4 * w, 748., 338., 748.).r(0., 748., 0., 362.).r(0., -20., 338., -20.).points,
                at(s + 5., y + k).l(wide - s - 2., y + k).q(0.62, 0.58, wide - s - 14., 748. - t, 338., 748. - t)
                    .q(0.58, 0.62, s + 18., 748. - t, s + 5., y + k).points,
            ]])
        }
        'f' => {
            let (x, k) = (96., 0.88 * t);
            let wide = x + s + 134.;
            cap(16., wide, 18., one(at(x, 0.).l(x + s, 0.).l(x + s, LOW - k).l(wide, LOW - k).l(wide, LOW).l(x + s, LOW).l(x + s, 806.)
                .c(x + s, 880., x + s + 28., 1014. - t, x + s + 88., 1014. - t).c(x + s + 106., 1014. - t, x + s + 120., 906., wide, 904.).l(wide, 1008.)
                .c(x + s + 114., 1012., x + s + 92., 1014., x + s + 66., 1014.).c(152., 1014., x, 944., x, 816.).l(x, LOW).l(0., LOW).l(0., LOW - k).l(x, LOW - k).points))
        }
        'g' => {
            let r = bowl;
            cap(52., r, 81., vec![vec![
                at(302., -307.).c(520., -307., r, -204., r, 12.).l(r, LOW).l(r - s + 5., LOW).l(r - s + 5., 634.)
                    .c(r - s - 50., 712., r - s - 134., 748., 296., 748.).r(0., 748., 0., 368.).r(0., -10., 298., -10.)
                    .c(388., -10., r - s - 50., 24., r - s, 100.).l(r - s, 4.).c(r - s, -132., 440., 0.92 * t - 307., 306., 0.92 * t - 307.)
                    .q(0.6, 0.62, 37. + 0.97 * s, 0.92 * t - 307., 27. + 0.97 * s, -96.).l(27., -96.).c(34., -228., 138., -307., 302., -307.).points,
                oval(s, t - 10., r - s, 748. - t),
            ]])
        }
        'h' => cap(90., arch, 88., enn(CAP)),
        'i' => cap(92., s, 92., vec![vec![block(0., 0., s, LOW)], vec![block(0., CAP - 1.14 * s, s, CAP)]]),
        'j' => {
            let wide = s + 122.;
            cap(-26., wide, 92., vec![
                vec![at(wide - s, LOW).l(wide - s, -104.).c(wide - s, -172., 86., 0.95 * t - 304., 0., 0.95 * t - 300.).l(0., -302.)
                    .c(152., -314., wide, -254., wide, -96.).l(wide, LOW).points],
                vec![block(wide - s, CAP - 1.14 * s, wide, CAP)],
            ])
        }
        'k' => {
            let wide = 608. + 0.4 * w;
            cap(92., wide, 4., one(kay(wide, LOW, s, 1.24 * s, wide - 30. - 1.24 * s, 1.0, 1.55)))
        }
        'l' => cap(92., s, 92., one(block(0., 0., s, CAP))),
        'm' => {
            let wide = 980. + 1.1 * w;
            let m = (wide - s) / 2.;
            cap(90., wide, 88., one(at(0., 0.).l(s, 0.).l(s, 430.).r(s, 748. - t, 0.5 * (s + m) + 16., 748. - t)
                .r(m, 748. - t, m, 500.).l(m, 0.).l(m + s, 0.).l(m + s, 430.).r(m + s, 748. - t, 0.5 * (m + wide) + 16., 748. - t)
                .r(wide - s, 748. - t, wide - s, 500.).l(wide - s, 0.).l(wide, 0.).l(wide, 516.).r(wide, 748., 0.5 * (m + wide) + 58., 748.)
                .c(0.5 * (m + wide) - 38., 748., m + s + 40., 706., m + s - 14., 626.).c(m + s - 46., 708., m - 14., 748., 0.5 * (s + m) + 52., 748.)
                .c(0.5 * (s + m) - 36., 748., s + 44., 704., s - 5., 624.).l(s - 5., LOW).l(0., LOW).points))
        }
        'n' => cap(90., arch, 88., enn(LOW)),
        'o' => {
            let wide = 677. + 0.5 * w;
            cap(48., wide, 48., vec![vec![oval(0., -20., wide, 748.), oval(s, t - 20., wide - s, 748. - t)]])
        }
        'p' => cap(81., bowl, 52., pee()),
        'q' => cap(52., bowl, 81., mirror(pee(), bowl)),
        'r' => {
            let wide = s + 238.;
            cap(92., wide, 2., one(at(0., 0.).l(s, 0.).l(s, 384.).c(s, 546., s + 84., 748. - 1.12 * t, s + 196., 748. - 1.12 * t)
                .c(s + 212., 748. - 1.12 * t, s + 226., 748. - 1.12 * t, wide, 746. - 1.1 * t).l(wide, 746.).c(wide - 10., 748., wide - 20., 748., wide - 32., 748.)
                .c(s + 118., 748., s + 44., 692., s - 6., 586.).l(s - 6., LOW).l(0., LOW).points))
        }
        's' => {
            let (wide, k) = (604. + 0.35 * w, 0.92 * t);
            let x = |v: f64| v * wide / 604.;
            cap(42., wide, 40., one(at(0., 226.).c(6., 60., x(122.), -20., x(306.), -20.).c(x(492.), -20., wide, 62., wide, 210.)
                .c(wide, 322., x(538.), 382., x(408.), 414.).c(x(346.), 429., x(284.), 442., x(232.), 456.).c(x(168.), 473., 16. + s, 494., 16. + s, 542.)
                .q(0.63, 0.55, 16. + s, 748. - k, x(296.), 748. - k).q(0.6, 0.68, x(574.) - s, 748. - k, x(580.) - s, 516.).l(x(580.), 516.)
                .c(x(572.), 664., x(472.), 748., x(298.), 748.).c(x(124.), 748., 16., 662., 16., 530.).c(16., 418., x(82.), 362., x(206.), 330.)
                .c(x(262.), 316., x(322.), 303., x(374.), 288.).c(x(440.), 269., wide - s, 250., wide - s, 198.)
                .q(0.6, 0.53, wide - s, k - 20., x(310.), k - 20.).q(0.63, 0.67, 0.98 * s + 8., k - 20., 0.98 * s, 226.).points))
        }
        't' => {
            let (x, k) = (94., 0.88 * t);
            let wide = x + s + 126.;
            cap(16., wide, 24., one(at(x, 152.).c(x, 38., x + 48., -12., x + s + 24., -12.).c(x + s + 62., -12., x + s + 94., -8., wide, 0.).l(wide, 0.92 * t)
                .c(x + s + 108., 90., x + s + 88., 88. + 0.3 * w, x + s + 68., 88. + 0.3 * w).c(x + s + 20., 88. + 0.3 * w, x + s, 108. + 0.3 * w, x + s, 172.).l(x + s, LOW - k).l(wide, LOW - k)
                .l(wide, LOW).l(x + s, LOW).l(x + s, 932.).l(x, 932.).l(x, LOW).l(0., LOW).l(0., LOW - k).l(x, LOW - k).points))
        }
        'u' => cap(88., arch, 90., turn(enn(LOW), arch, LOW)),
        'v' => cap(12., 674. + 0.6 * w, 12., one(vee(674. + 0.6 * w, LOW, 1.12 * s, 0.56 * s))),
        'w' => cap(16., 984. + 1.1 * w, 16., one(double(984. + 1.1 * w, LOW, 1.05 * s, 0.53 * s))),
        'x' => cap(14., 670. + 0.6 * w, 14., one(ex(670. + 0.6 * w, LOW, 1.26 * s))),
        'y' => {
            let (wide, a) = (668. + 0.6 * w, 1.12 * s);
            let m = wide / 2.;
            // The right stroke runs on into the tail.
            let lean = (m + 0.56 * s - wide) / LOW;
            let right = |y: f64| wide + lean * (LOW - y);
            let left = [[0., LOW], [m - 0.56 * s, 0.]];
            let crotch = upright([a, LOW], [m - 0.56 * s + a, 0.], m);
            let foot = right(-96.) - 0.02 * s;
            cap(12., wide, 12., one(at(0., LOW).l(left[1][0], 0.).l(left[1][0] + 10., -26.).c(left[1][0] - 28., -140., 212., -307. + t, 148., -307. + t)
                .c(116., -307. + t, 92., -304. + t, 66., -297. + t).l(66., -297.).c(100., -304., 128., -307., 166., -307.)
                .c(292., -307., 344., -238., foot, -96.).l(wide, LOW).l(wide - a, LOW).l(crotch[0], crotch[1]).l(a, LOW).points))
        }
        'z' => cap(40., 612. + 0.2 * w, 40., one(zed(612. + 0.2 * w, LOW, 1.32 * s, 0.94 * t))),
        '0' => {
            let wide = 671. + 0.3 * w;
            cap(51., wide, 51., vec![vec![
                at(wide / 2., -25.).c(wide - 116., -25., wide, 158., wide, 490.).c(wide, 822., wide - 116., 1005., wide / 2., 1005.)
                    .c(116., 1005., 0., 822., 0., 490.).c(0., 158., 116., -25., wide / 2., -25.).points,
                at(wide / 2., t - 25.).c(wide - c - 46., t - 25., wide - c, 226., wide - c, 490.).c(wide - c, 754., wide - c - 46., 1005. - t, wide / 2., 1005. - t)
                    .c(c + 46., 1005. - t, c, 754., c, 490.).c(c, 226., c + 46., t - 25., wide / 2., t - 25.).points,
            ]])
        }
        '1' => {
            let wide = 236. + c;
            cap(138., wide, 773. - 138. - wide + 0.3 * w, one(at(236., 0.).l(wide, 0.).l(wide, 985.).l(wide - 0.8 * c, 985.)
                .c(236., 872., 150., 818., 0., 812.).l(0., 812. - 0.86 * t).l(236., 812. - 0.86 * t).points))
        }
        '2' => {
            let wide = 676. + 0.3 * w;
            cap(46., wide, 51., one(at(0., 0.).l(wide, 0.).l(wide, 1.04 * t).l(176. + 0.7 * w, 1.04 * t).c(212. + 0.6 * w, 212., 298., 268., 432., 350.)
                .c(592., 448., wide, 548., wide, 706.).c(wide, 886., 546., 1005., 350., 1005.).c(142., 1005., 14., 876., 12., 652.).l(12. + 0.95 * c, 652.)
                .q(0.62, 0.6, 16. + 0.95 * c, 1005. - t, 346., 1005. - t).q(0.59, 0.61, wide - c, 1005. - t, wide - c, 700.)
                .c(wide - c, 598., 494. - 0.3 * w, 536., 356., 452.).c(118., 306., 14., 216., 0., 0.).points))
        }
        '3' => {
            let wide = 680. + 0.3 * w;
            let up = wide - 30.;
            cap(44., wide, 49., one(at(0., 304.).c(4., 98., 130., -25., 340., -25.).c(546., -25., wide, 96., wide, 284.).c(wide, 408., wide - 66., 492., wide - 172., 524.)
                .c(up - 58., 562., up, 638., up, 738.).c(up, 900., 520., 1005., 336., 1005.).c(142., 1005., 24., 890., 18., 688.).l(18. + 0.95 * c, 688.)
                .q(0.62, 0.6, 22. + 0.95 * c, 1005. - t, 334., 1005. - t).q(0.6, 0.6, up - c, 1005. - t, up - c, 736.).q(0.66, 0.59, up - c, 522. + 0.5 * t, 330., 522. + 0.5 * t)
                .l(262., 522. + 0.5 * t).l(262., 522. - 0.5 * t).l(328., 522. - 0.5 * t).q(0.61, 0.64, wide - c, 522. - 0.5 * t, wide - c, 282.)
                .q(0.63, 0.58, wide - c, t - 25., 340., t - 25.).q(0.63, 0.63, 0.96 * c + 2., t - 25., 0.96 * c, 304.).points))
        }
        '4' => {
            let (wide, x, y) = (696. + 0.2 * w, 432. - 0.3 * w, 228.);
            let edge = [[0., y + 1.12 * t], [x - 6., 985.]];
            let run = 1.17 * c;
            let inner = edge.map(|[a, b]| [a + run, b]);
            cap(36., wide, 41., vec![vec![
                vec![[x, 0.], [x + c, 0.], [x + c, y], [wide, y], [wide, y + t], [x + c, y + t], [x + c, 985.], edge[1], edge[0], [0., y], [x, y]],
                vec![level(inner[0], inner[1], y + t), [x, y + t], upright(inner[0], inner[1], x)],
            ]])
        }
        '5' => {
            let wide = 684. + 0.3 * w;
            cap(42., wide, 47., one(at(0., 262.).c(18., 76., 142., -25., 332., -25.).c(546., -25., wide, 118., wide, 324.).c(wide, 520., 556., 654., 372., 654.)
                .c(296., 654., 226., 632., 176. + 0.5 * w, 596.).l(210. + 0.6 * w, 985. - t).l(634., 985. - t).l(634., 985.).l(112., 985.).l(34., 472.).l(34. + 0.92 * c, 460.)
                .q(0.6, 0.5, 60. + 0.92 * c, 654. - 0.96 * t, 338., 654. - 0.96 * t).q(0.6, 0.61, wide - c, 654. - 0.96 * t, wide - c, 320.).q(0.63, 0.58, wide - c, t - 25., 332., t - 25.)
                .q(0.58, 0.62, 0.98 * c + 10., t - 25., 0.98 * c, 262.).points))
        }
        '6' => cap(49., 675. + 0.3 * w, 49., six()),
        '7' => cap(56., 660., 57. + 0.3 * w, one(at(178. - 0.4 * w, 0.).l(178. - 0.4 * w + 1.09 * c, 0.).c(342., 320., 470., 640., 660., 985. - 0.98 * t).l(660., 985.).l(0., 985.)
            .l(0., 985. - t).l(524. - 0.3 * w, 985. - t).c(334. - 0.3 * w, 640., 206. - 0.4 * w, 320., 178. - 0.4 * w, 0.).points)),
        '8' => {
            let wide = 684. + 0.3 * w;
            let (m, up) = (wide / 2., 30.);
            let mid = 522.;
            cap(44., wide, 45., vec![vec![
                at(m, -25.).c(wide - 132., -25., wide, 92., wide, 272.).c(wide, 392., wide - 64., 480., wide - 166., 524.).c(wide - up - 54., 566., wide - up, 638., wide - up, 740.)
                    .c(wide - up, 902., wide - 158., 1005., m, 1005.).c(158., 1005., up, 902., up, 740.).c(up, 638., up + 54., 566., 166., 524.)
                    .c(64., 480., 0., 392., 0., 272.).c(0., 92., 132., -25., m, -25.).points,
                oval(c - 2., t - 25., wide - c + 2., mid - 0.5 * t), oval(up + c - 6., mid + 0.5 * t, wide - up - c + 6., 1005. - t),
            ]])
        }
        '9' => cap(49., 675. + 0.3 * w, 49., turn(six(), 675. + 0.3 * w, 980.)),
        '.' => cap(121., dot, 121., one(block(0., 0., dot, dot))),
        ',' | ';' => {
            let mut all = one(at(0., dot).l(0., 0.).l(0.5 * dot, 0.).c(0.5 * dot, -78., 0.34 * dot, -112., 0., -122.).l(0., -196.)
                .c(0.66 * dot, -182., dot, -110., dot, -8.).l(dot, dot).points);
            if ch == ';' {
                all.push(vec![block(0., LOW - dot, dot, LOW)]);
            }
            cap(121., dot, 121., all)
        }
        ':' => cap(121., dot, 121., vec![vec![block(0., 0., dot, dot)], vec![block(0., LOW - dot, dot, LOW)]]),
        '!' => cap(124., dot, 124., vec![vec![block(0., 0., dot, dot)], vec![vec![
            [0.2 * dot, 276.], [0.8 * dot, 276.], [dot, 640.], [dot, CAP], [0., CAP], [0., 640.],
        ]]]),
        '?' => {
            let (wide, x) = (644. + 0.3 * w, 322. - 0.5 * c);
            cap(66., wide, 58., vec![vec![at(x, 272.).l(x + 0.98 * c, 272.).c(x + 0.98 * c, 392., 432., 440., 512., 512.).c(592., 584., wide, 654., wide, 756.)
                .c(wide, 918., 518., 1027., 328., 1027.).c(126., 1027., 4., 904., 0., 690.).l(0.95 * c, 690.).q(0.62, 0.6, 0.95 * c + 4., 1027. - t, 326., 1027. - t)
                .q(0.58, 0.59, wide - c, 1027. - t, wide - c, 750.).c(wide - c, 678., 466. - 0.4 * w, 630., 400. - 0.4 * w, 570.).c(300. - 0.3 * w, 480., x, 404., x, 272.).points],
                vec![block(322. - 0.5 * dot, 0., 322. + 0.5 * dot, dot)]])
        }
        '\'' | '"' => {
            let a = 0.98 * c;
            let tick = |x: f64| vec![vec![[x + 0.16 * a, 640.], [x + 0.84 * a, 640.], [x + a, 860.], [x + a, CAP], [x, CAP], [x, 860.]]];
            if ch == '"' { cap(92., 2.75 * a, 92., vec![tick(0.), tick(1.75 * a)]) } else { cap(92., a, 92., vec![tick(0.)]) }
        }
        '(' | ')' => {
            let x = 1.33 * c - 57.;
            let p = one(at(176., 1027.).l(176. + 0.86 * c, 1027.).c(x - 30., 770., x - 30., -30., 176. + 0.86 * c, DROP).l(176., DROP).c(-58., -40., -58., 780., 176., 1027.).points);
            let wide = 176. + 0.86 * c;
            if ch == '(' { cap(86., wide, 36., p) } else { cap(36., wide, 86., mirror(p, wide)) }
        }
        '[' | ']' => {
            let (wide, k) = (s + 142., 0.86 * t);
            let p = one(vec![[0., DROP], [wide, DROP], [wide, DROP + k], [s, DROP + k], [s, 1027. - k], [wide, 1027. - k], [wide, 1027.], [0., 1027.]]);
            if ch == '[' { cap(88., wide, 36., p) } else { cap(36., wide, 88., mirror(p, wide)) }
        }
        '{' | '}' => {
            let (a, k, y) = (108., 0.84 * t, 368.);
            let (b, wide) = (a + s, a + s + 128.);
            let p = one(at(wide, 1027.).l(b + 60., 1027.).c(162., 1027., a, 962., a, 842.).l(a, 572.).c(a, 462., 78., y + 0.46 * t, 0., y + 0.46 * t).l(0., y - 0.46 * t)
                .c(78., y - 0.46 * t, a, 274., a, 164.).l(a, -106.).c(a, -226., 162., DROP, b + 60., DROP).l(wide, DROP).l(wide, DROP + k).l(b + 86., DROP + k)
                .c(b + 24., DROP + k, b, -168., b, -98.).l(b, 184.).c(b, 288., b - 26., 340., b - 92., y).c(b - 26., 396., b, 448., b, 552.).l(b, 834.)
                .c(b, 904., b + 24., 1027. - k, b + 86., 1027. - k).l(wide, 1027. - k).points);
            if ch == '{' { cap(56., wide, 48., p) } else { cap(48., wide, 56., mirror(p, wide)) }
        }
        '/' | '\\' => {
            let (wide, a) = (398., 0.86 * s);
            let p = one(vec![[0., -27.], [a, -27.], [wide, 1027.], [wide - a, 1027.]]);
            cap(14., wide, 14., if ch == '/' { p } else { mirror(p, wide) })
        }
        '|' => cap(130., 0.84 * s, 130., one(block(0., DROP, 0.84 * s, 1027.))),
        '-' => cap(62., 352., 62., one(block(0., 324., 352., 324. + 1.08 * t))),
        '–' => cap(12., 750., 12., one(block(0., 330., 750., 330. + 0.96 * t))),
        '—' => cap(12., 1368., 12., one(block(0., 330., 1368., 330. + 0.96 * t))),
        '_' => cap(12., 750., 12., one(block(0., -206., 750., -206. + 0.72 * t))),
        '+' => {
            let (h, k) = (0.47 * t, 352.);
            let y = 466.;
            cap(54., 2. * k, 54., one(vec![
                [k - h, y - k], [k + h, y - k], [k + h, y - h], [2. * k, y - h], [2. * k, y + h], [k + h, y + h],
                [k + h, y + k], [k - h, y + k], [k - h, y + h], [0., y + h], [0., y - h], [k - h, y - h],
            ]))
        }
        '=' => cap(54., 704., 54., vec![vec![block(0., 466. - 58. - 0.94 * t, 704., 408.)], vec![block(0., 524., 704., 524. + 0.94 * t)]]),
        '<' | '>' => {
            let (wide, y, k) = (704., 466., 0.62 * t);
            let p = one(vec![[0., y - 0.8 * k], [wide, y - 318.], [wide, y - 318. + 1.75 * k], [214., y], [wide, y + 318. - 1.75 * k], [wide, y + 318.], [0., y + 0.8 * k]]);
            cap(54., wide, 54., if ch == '<' { p } else { mirror(p, wide) })
        }
        '*' => {
            // Six arms, one pair level.
            let (r, h, y) = (246., 0.4 * t, 772.);
            let arms = [[1., 0.], [0.5, 0.8660254], [-0.5, 0.8660254], [-1., 0.], [-0.5, -0.8660254], [0.5, -0.8660254]];
            let mut p = vec![];
            for (i, [a, b]) in arms.into_iter().enumerate() {
                let next = arms[(i + 1) % 6];
                p.push([r + r * a + h * b, y + r * b - h * a]);
                p.push([r + r * a - h * b, y + r * b + h * a]);
                // Neighbouring edges meet on the line between two arms.
                p.push([r + (a + next[0]) * h * 1.1547005, y + (b + next[1]) * h * 1.1547005]);
            }
            cap(26., 2. * r, 26., one(p))
        }
        '#' => {
            let (h, k, wide) = (985., 0.42 * s, 734.);
            let bars = [[262., 262. + 0.84 * t], [612., 612. + 0.84 * t]];
            let x = |i: f64, side: f64, y: f64| [172. + 274. * i + side * k + 116. * y / h, y];
            let [[a, b], [e, f]] = bars;
            cap(20., wide, 20., vec![vec![
                vec![
                    x(0., -1., 0.), x(0., 1., 0.), x(0., 1., a), x(1., -1., a), x(1., -1., 0.), x(1., 1., 0.), x(1., 1., a), [wide - 34., a], [wide - 34., b],
                    x(1., 1., b), x(1., 1., e), [wide, e], [wide, f], x(1., 1., f), x(1., 1., h), x(1., -1., h), x(1., -1., f), x(0., 1., f),
                    x(0., 1., h), x(0., -1., h), x(0., -1., f), [34., f], [34., e], x(0., -1., e), x(0., -1., b), [0., b], [0., a], x(0., -1., a),
                ],
                vec![x(0., 1., b), x(1., -1., b), x(1., -1., e), x(0., 1., e)],
            ]])
        }
        '$' => {
            let wide = 700. + 0.3 * w;
            let mut p = ess(wide, Some(0.33 * s));
            for q in &mut p {
                q[1] = 490. + (q[1] - 500.) * 0.95;
            }
            cap(36., wide, 38., one(p))
        }
        '%' => {
            let (r, h, a) = (424. + 0.3 * w, 500., 0.8 * s);
            let wide = 2. * r + 300.;
            let ring = |x: f64, y: f64| vec![oval(x, y, x + r, y + h), oval(x + a, y + 0.8 * t, x + r - a, y + h - 0.8 * t)];
            let m = wide / 2.;
            cap(52., wide, 52., vec![ring(0., 505.), ring(wide - r, -25.), vec![vec![
                [m - 214. - 0.4 * a, -25.], [m - 214. + 0.6 * a, -25.], [m + 214. + 0.4 * a, 1005.], [m + 214. - 0.6 * a, 1005.],
            ]]])
        }
        '&' => {
            let d = 0.92 * c;
            cap(56., 862., 6., vec![vec![
                at(690. - 0.5 * w, 0.).l(862., 0.).l(712., 182.).c(764., 262., 790., 356., 796., 470.).l(796. - 0.9 * c, 470.).c(796. - 0.9 * c - 4., 396., 654. - 0.6 * w, 336., 634. - 0.6 * w, 288.)
                    .l(446. - 0.1 * w, 516.).c(566., 584., 624., 664., 624., 776.).c(624., 922., 520., 1015., 368., 1015.).c(212., 1015., 106., 920., 106., 772.)
                    .c(106., 694., 140., 624., 208., 542.).c(70., 474., 0., 382., 0., 258.).c(0., 88., 126., -25., 322., -25.).c(442., -25., 546., 16., 622. - 0.3 * w, 88.).points,
                at(272. + 0.1 * w, 462. - 0.3 * w).l(556. - 0.4 * w, 170. + 0.2 * w).c(494. - 0.4 * w, 112. + 0.4 * w, 418., t - 25., 336., t - 25.).q(0.62, 0.6, c, t - 25., c, 264.)
                    .c(c, 348., 184. + 0.6 * w, 412. - 0.2 * w, 272. + 0.1 * w, 462. - 0.3 * w).points,
                at(350., 594. + 0.4 * w).c(458. - 0.2 * w, 650. + 0.4 * w, 624. - d, 708., 624. - d, 780.).q(0.6, 0.55, 624. - d, 1015. - 0.95 * t, 366., 1015. - 0.95 * t)
                    .q(0.55, 0.58, 106. + d, 1015. - 0.95 * t, 106. + d, 774.).c(106. + d, 716., 268. + 0.3 * w, 678. + 0.2 * w, 350., 594. + 0.4 * w).points,
            ]])
        }
        '@' => {
            let (wide, k) = (1130., 0.6 * s);
            cap(60., wide, 60., vec![vec![
                at(866., 24.).c(780., -12., 672., -34., 566., -34.).r(0., -34., 0., 496.).r(0., 1027., 576., 1027.).c(906., 1027., wide, 838., wide, 574.)
                    .c(wide, 342., 1000., 190., 838., 190.).c(762., 190., 716., 226., 706., 290.).c(658., 224., 590., 190., 510., 190.).c(376., 190., 288., 288., 288., 434.)
                    .c(288., 632., 424., 786., 594., 786.).c(674., 786., 736., 748., 768., 684.).l(784., 768.).l(784. + 0.98 * k, 768.).l(790. + 0.4 * k, 352.)
                    .c(776. + 0.4 * k, 292., 800. + 0.4 * k, 190. + k, 850., 190. + k).c(948., 190. + k, wide - k, 398., wide - k, 578.)
                    .c(wide - k, 802., 852., 1027. - k, 576., 1027. - k).r(k, 1027. - k, k, 496.).r(k, k - 34., 572., k - 34.).c(664., k - 34., 756., 46. + 0.3 * k, 838., 24. + k).points,
                at(526., 190. + k).c(642., 190. + k, 738., 392., 738., 544.).c(738., 648., 682., 786. - k, 598., 786. - k).c(470., 786. - k, 288. + 1.1 * k, 580., 288. + 1.1 * k, 436.)
                    .c(288. + 1.1 * k, 326., 438., 190. + k, 526., 190. + k).points,
            ]])
        }
        '^' => {
            let (wide, a) = (560., 1.02 * s);
            let m = wide / 2.;
            let tip = 0.5 * s;
            cap(48., wide, 48., one(vec![[0., 520.], [a, 520.], upright([a, 520.], [m - tip + a, 985.], m), [wide - a, 520.], [wide, 520.], [m + tip, 985.], [m - tip, 985.]]))
        }
        '~' => {
            let h = 0.52 * t;
            cap(54., 704., 54., one(at(0., 420. - h).c(118., 584. - h, 226., 552. - h, 352., 470. - h).c(478., 388. - h, 590., 350. - h, 704., 520. - h)
                .l(704., 520. + h).c(590., 350. + h, 478., 388. + h, 352., 470. + h).c(226., 552. + h, 118., 584. + h, 0., 420. + h).points))
        }
        '`' => cap(60., 250. + 0.3 * w, 60., one(vec![[0., CAP], [1.25 * c, CAP], [250. + 0.3 * w, 790.], [250. + 0.3 * w - 0.8 * c, 790.]])),
        '°' => {
            let r = 420.;
            cap(66., r, 66., vec![vec![oval(0., 1005. - r, r, 1005.), oval(0.8 * s, 1005. - r + 0.8 * s, r - 0.8 * s, 1005. - 0.8 * s)]])
        }
        '⌘' => {
            // Four loops around a square.
            let (k, wide) = (0.86 * t, 1000.);
            let a = 0.5 * wide - 180.;
            let corner = a + k;
            let lobe = |flip: [bool; 2]| -> Vec<Point> {
                // Quarter of the outline from the lower bar round one loop.
                let r = corner;
                let p = at(corner, a).l(corner, 0.5 * r).c(corner, 0.5 * r * 0.45, 0.5 * r * 1.55, 0., 0.5 * r, 0.).r(0., 0., 0., 0.5 * r)
                    .c(0., 0.5 * r * 1.55, 0.5 * r * 0.45, corner, 0.5 * r, corner).l(a, corner).points;
                p.into_iter().map(|[x, y]| [if flip[0] { wide - x } else { x }, if flip[1] { wide - y } else { y }]).collect()
            };
            let mut outer: Vec<Point> = vec![];
            for (flip, back) in [([false, false], false), ([false, true], true), ([true, true], false), ([true, false], true)] {
                let mut p = lobe(flip);
                if back {
                    p.reverse();
                }
                outer.extend(p);
            }
            let hole = |x: bool, y: bool| {
                let r = corner;
                let p = at(corner - k, corner - k).l(corner - k, 0.5 * r).r(corner - k, k, 0.5 * r, k).r(k, k, k, 0.5 * r).r(k, corner - k, 0.5 * r, corner - k).points;
                p.into_iter().map(|[a, b]| [if x { wide - a } else { a }, if y { wide - b } else { b }]).collect::<Vec<_>>()
            };
            cap(60., wide, 60., vec![vec![
                outer, block(corner, corner, wide - corner, wide - corner), hole(false, false), hole(true, false), hole(false, true), hole(true, true),
            ]])
        }
        _ => return None,
    };
    let mut islands = islands;
    for path in islands.iter_mut().flatten() {
        path.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 3.);
        if let (Some(a), Some(b)) = (path.first(), path.last()) {
            if path.len() > 1 && (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 3. {
                path.pop();
            }
        }
        let area: f64 = (0..path.len())
            .map(|i| {
                let (a, b) = (path[i], path[(i + 1) % path.len()]);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum();
        if area < 0. {
            path.reverse();
        }
    }
    Some(Glyph { bearing: [left, ink, right], islands })
}
