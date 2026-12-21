use egui::*;
use nova_rust::{desk::Desk, model::*};
fn main() {
    let (w, h) = (1190usize, 820usize);
    let ctx = Context::default();
    // Папка со шрифтами: на Linux Segoe UI нет, можно подставить похожий.
    if let Some(dir) = std::env::args().nth(1) {
        nova_rust::kit::install(&ctx, dir.as_ref());
    }
    let mut app = Desk::new(Data::default(), std::env::temp_dir().join(uid()));
    let mut tex = vec![0u8; 4096 * 4096];
    for n in 0..15 {
        app.page = n;
        for frame in 0..3 {
            let out = ctx.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(w as f32, h as f32))),
                    ..Default::default()
                },
                |ctx| app.frame(ctx),
            );
            for (_, delta) in out.textures_delta.set {
                let [x, y] = delta.pos.unwrap_or([0, 0]);
                if let ImageData::Font(img) = delta.image {
                    for (k, c) in img.srgba_pixels(None).enumerate() {
                        tex[(k / img.width() + y) * 4096 + x + k % img.width()] = c.a()
                    }
                }
            }
            if frame != 2 {
                continue;
            }
            let size = ctx.fonts(|f| f.font_image_size());
            let mut dest = vec![0u8; w * h * 3];
            for sh in ctx.tessellate(out.shapes, 1.) {
                let clip = sh.clip_rect;
                let epaint::Primitive::Mesh(mesh) = sh.primitive else {
                    continue;
                };
                for tri in mesh.indices.chunks_exact(3) {
                    let vs = [
                        mesh.vertices[tri[0] as usize],
                        mesh.vertices[tri[1] as usize],
                        mesh.vertices[tri[2] as usize],
                    ];
                    let [a, b, c] = vs.map(|v| v.pos);
                    let lo = a.min(b).min(c).max(clip.min);
                    let hi = a.max(b).max(c).min(clip.max);
                    let det = |v: Vec2, u: Vec2| v.x * u.y - v.y * u.x;
                    let d = det(b - a, c - a);
                    if d.abs() < 0.0001 {
                        continue;
                    }
                    for y in lo.y as usize..(hi.y.ceil() as usize).min(h) {
                        for x in lo.x as usize..(hi.x.ceil() as usize).min(w) {
                            let t = pos2(x as f32 + 0.5, y as f32 + 0.5) - a;
                            let i = det(t, c - a) / d;
                            let j = det(b - a, t) / d;
                            let k = 1. - i - j;
                            if i < 0. || j < 0. || k < 0. {
                                continue;
                            }
                            let uv = vs[0].uv.to_vec2() * k
                                + vs[1].uv.to_vec2() * i
                                + vs[2].uv.to_vec2() * j;
                            let val = tex[(uv.y * size[1] as f32) as usize * 4096
                                + (uv.x * size[0] as f32) as usize]
                                as f32
                                / 255.;
                            let ch = |z: usize| {
                                (vs[0].color[z] as f32 * k
                                    + vs[1].color[z] as f32 * i
                                    + vs[2].color[z] as f32 * j)
                                    * val
                            };
                            for m in 0..3 {
                                let o = (x + y * w) * 3 + m;
                                dest[o] = (ch(m) + dest[o] as f32 * (1. - ch(3) / 255.)) as u8
                            }
                        }
                    }
                }
            }
            let file = format!("page{n}.ppm");
            let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
            out.extend(dest);
            std::fs::write(file, out).unwrap();
        }
    }
}
