//! Timed pixel layers in the source artwork's 420 × 100 and 94 × 49 grids.
use super::*;

pub fn banner_height(width: f32, height: f32) -> f32 {
    ((width - view::SIDE - 44.) / 4.2)
        .min((height - 400.) * 0.63)
        .clamp(134., 480.)
}
struct Grid<'a> {
    origin: Point<Pixels>,
    scale: f32,
    window: &'a mut Window,
}
impl Grid<'_> {
    fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, c: u32) {
        let p = |x: i32| px((x as f32 * self.scale).round());
        let min = self.origin + point(p(x), p(y));
        let dim = size(p(x + width) - p(x), p(y + height) - p(y));
        self.window.paint_quad(fill(Bounds::new(min, dim), rgb(c)))
    }
    fn glint(&mut self, x: i32, y: i32, t: i32, c: u32) {
        let r = match t.rem_euclid(26) {
            0 | 4 => 0,
            1 | 3 => 1,
            2 => 2,
            _ => return,
        };
        self.rect(x - r, y, 1 + 2 * r, 1, c);
        self.rect(x, y - r, 1, 1 + 2 * r, c)
    }
    fn airship(&mut self, t: i32, accent: u32) {
        // A striped envelope, lit cabin, propeller and a tiny pennant.
        let x = 450 - (t * 2) % 500;
        let y = 14 + (4. * (t as f32 * 0.105).sin()).round() as i32;
        let ink = 0x392751;
        self.rect(x + 4, y + 8, 1, 6, ink);
        self.rect(x + 12, y + 8, 1, 6, ink);
        self.rect(x + 3, y + 13, 12, 3, ink);
        self.rect(x + 5, y + 16, 8, 1, ink);
        self.rect(x + 4, y + 13, 10, 2, 0xde775e);
        for i in [5, 8, 11] {
            self.rect(x + i, y + 13, 2, 1, 0xffedac);
        }
        for (j, inset) in [6, 3, 2, 1, 0, 0, 0, 1, 2, 3, 6].into_iter().enumerate() {
            self.rect(x + inset, y + j as i32, 19 - inset * 2, 1, ink);
            if j == 0 || j == 10 {
                continue;
            }
            self.rect(
                x + inset + 1,
                y + j as i32,
                17 - inset * 2,
                1,
                if j > 7 { 0xd45d67 } else { accent },
            );
            for k in [5, 11] {
                if k > inset {
                    self.rect(
                        x + k,
                        y + j as i32,
                        2,
                        1,
                        if j > 6 { 0xffc382 } else { 0xfff0c0 },
                    )
                }
            }
        }
        self.rect(x + 7, y + 2, 4, 1, 0xffffff);
        self.rect(x + 18, y + 5, 4, 2, ink);
        self.rect(x + 21, y + 3, 1, if t % 2 == 0 { 6 } else { 3 }, 0xffe7a0);
        for i in 0..5 {
            self.rect(x + 21 + i, y + 4 + ((t + i) / 2) % 2, 1, 2, accent)
        }
        for i in 0..3 {
            let d = (t + i * 4) % 12;
            self.rect(x + 22 + d, y + 8 + i, 2, 1, 0xffebba)
        }
    }
    fn landscape(&mut self, t: i32, theme: usize) {
        let accent = [0xfb715f, 0x48c5cb, 0xbd80fa][theme];
        let light = [0xfff6bc, 0xe3ffff, 0xcaeeff][theme];
        for (i, (x, y)) in [
            (13, 19),
            (45, 9),
            (172, 15),
            (213, 38),
            (250, 8),
            (281, 26),
            (377, 14),
            (266, 48),
        ]
        .into_iter()
        .enumerate()
        {
            self.glint(x, y, t + 7 * i as i32, light)
        }
        for i in 0..3 {
            let phase = (t + i * 39) % 126;
            if phase < 25 {
                let x = 160 + i * 116 - 3 * phase;
                for j in 0..10 {
                    self.rect(
                        x + 2 * j,
                        7 + phase - j,
                        2,
                        1,
                        if j < 3 { 0xffffff } else { light },
                    )
                }
            }
        }
        // Water travels down the same columns as the painted falls.
        for x in [281, 283, 286, 288, 291] {
            for n in 0..2 {
                self.rect(x, 78 + (t * 2 + x * 7 + n * 11) % 23, 1, 3, 0xceffff);
            }
        }
        for x in [275, 352] {
            if (t + x) % 9 < 5 {
                self.rect(x - 1, 53, 4, 3, light)
            }
        }
        for j in 0..17 {
            let age = (t + j * 19) % 47;
            let x = if j % 2 == 0 { 303 } else { 373 };
            let sway = (5. * ((t + j * 4) as f32 * 0.24).sin()) as i32;
            self.rect(
                x + j % 9 - age / 2 + sway,
                44 + j % 11 + age,
                1 + (age + j) % 2,
                1,
                [0xffbdad, 0xd6ff92, 0xebadff][theme],
            );
        }
        self.airship(t, accent);
    }
    fn camp(&mut self, t: i32, theme: usize) {
        let c = [0xffda87, 0x95f7b4, 0xc8bcff][theme];
        for i in 0..9 {
            let x = 9 + (i * 13) % 80 + ((t as f32 * 0.15 + i as f32).sin() * 3.) as i32;
            let y = 6 + (i * 17) % 30 + ((t as f32 * 0.09 + i as f32).cos() * 3.) as i32;
            self.glint(x, y, t + 3 * i, c)
        }
        for i in 0..3 {
            let age = (t + 4 * i) % 13;
            self.rect(
                58 + ((t + age) / 3) % 3,
                37 - age,
                1,
                2,
                if age < 5 { 0xffe1ca } else { 0x74769b },
            )
        }
        if t % 25 < 5 {
            self.rect(44, 37, 3, 3, 0x436487)
        }
        for i in 0..3 {
            let y = 17 - (t + i * 2) % 12;
            self.rect(52 + i * 3, y, 2, 1, c)
        }
    }
}

pub fn scene(frame: u64, theme: usize, camp: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, w, _| {
            let (width, height) = if camp { (94., 49.) } else { (420., 100.) };
            let (bw, bh) = (f32::from(b.size.width), f32::from(b.size.height));
            let scale = (bw / width).max(bh / height);
            let origin = b.origin
                + point(
                    px((bw - width * scale) / 2.),
                    px((bh - height * scale) / 2.),
                );
            let mut g = Grid {
                origin,
                scale,
                window: w,
            };
            let tick = (frame % 1_000_000) as i32;
            if camp {
                g.camp(tick, theme)
            } else {
                g.landscape(tick, theme)
            }
        },
    )
    .absolute()
    .inset_0()
}
pub fn signal(frame: u64, color: u32) -> Div {
    let mut bars = view::row().gap(px(2.)).h(px(16.));
    for i in 0..6 {
        let h = [3., 6., 10., 15., 8., 5., 3., 3.][((frame / 2 + i) % 8) as usize];
        bars = bars.child(div().w(px(2.)).h(px(h)).bg(rgb(color)))
    }
    bars
}
#[cfg(test)]
mod tests {
    #[::core::prelude::v1::test]
    fn banner_uses_artwork_ratio_at_desktop_sizes() {
        for (w, h) in [(1360., 860.), (1920., 1040.)] {
            assert!(((w - 270.) / super::banner_height(w, h) - 4.2).abs() < 0.001);
        }
    }
}
