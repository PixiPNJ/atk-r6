//! Imagen del mouse con su halo, y ayudas para dibujar.
use std::thread;

pub type Color = [f32; 4]; // r, g, b (0..255) y opacidad (0..1), sin premultiplicar

pub const ACENTO: [f32; 3] = [0.0, 194.0, 255.0];
pub const ROJO: [f32; 3] = [255.0, 84.0, 74.0];
const JUNTA: [f32; 3] = [7.0, 9.0, 12.0];

/// Pone `c` con opacidad `a` encima de `base`.
pub fn sobre(base: &mut Color, c: [f32; 3], a: f32) {
    let a = a.clamp(0.0, 1.0);
    let total = a + base[3] * (1.0 - a);
    if total > 0.0 {
        for i in 0..3 {
            base[i] = (c[i] * a + base[i] * base[3] * (1.0 - a)) / total;
        }
    }
    base[3] = total;
}

/// Promedia muestras de cada píxel para suavizar los bordes. Devuelve RGBA sin premultiplicar.
pub fn pintar(w: usize, h: usize, muestras: usize, f: impl Fn(f32, f32) -> Color + Sync) -> Vec<u8> {
    let mut sal = vec![0u8; w * h * 4];
    let hilos = thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    let filas = h.div_ceil(hilos);
    thread::scope(|s| {
        for (k, trozo) in sal.chunks_mut(filas * w * 4).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (i, px) in trozo.chunks_mut(4).enumerate() {
                    let (x, y) = (i % w, i / w + k * filas);
                    let mut t = [0f32; 4];
                    for j in 0..muestras * muestras {
                        let paso = |n: usize| (n as f32 + 0.5) / muestras as f32;
                        let c = f(x as f32 + paso(j % muestras), y as f32 + paso(j / muestras));
                        for i in 0..3 {
                            t[i] += c[i] * c[3];
                        }
                        t[3] += c[3];
                    }
                    if t[3] > 0.0 {
                        for i in 0..3 {
                            px[i] = (t[i] / t[3]).round().clamp(0.0, 255.0) as u8;
                        }
                        px[3] = (t[3] / (muestras * muestras) as f32 * 255.0).round() as u8;
                    }
                }
            });
        }
    });
    sal
}

/// Medio ancho del mouse (0..1) a la altura `t` (0 = frente, 1 = palma). Igual que en Linux.
fn silueta(t: f32) -> f32 {
    const P: [(f32, f32); 7] =
        [(0.00, 0.80), (0.12, 0.90), (0.30, 0.88), (0.45, 0.86), (0.60, 0.94), (0.74, 1.00), (0.88, 1.00)];
    if t > 0.74 {
        return (1.0 - ((t - 0.74) / 0.26).powf(2.3)).max(0.0).sqrt();
    }
    let i = P.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(P.len() - 2);
    let (a, b) = (P[i], P[i + 1]);
    let pend = |k: usize| {
        let (l, r) = (P[k.saturating_sub(1)], P[(k + 1).min(P.len() - 1)]);
        (r.1 - l.1) / (r.0 - l.0)
    };
    let (h, u) = (b.0 - a.0, (t - a.0) / (b.0 - a.0));
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * a.1
        + (u3 - 2.0 * u2 + u) * h * pend(i)
        + (3.0 * u2 - 2.0 * u3) * b.1
        + (u3 - u2) * h * pend(i + 1)
}

/// Distancia con signo a un rectángulo redondeado (negativa por dentro).
pub fn caja(x: f32, y: f32, cx: f32, cy: f32, mw: f32, mh: f32, r: f32) -> f32 {
    let (dx, dy) = ((x - cx).abs() - mw + r, (y - cy).abs() - mh + r);
    dx.max(dy).min(0.0) + dx.max(0.0).hypot(dy.max(0.0)) - r
}

/// Color del cuerpo en coordenadas del dibujo, de `w`×`h`, o nada si cae fuera.
fn cuerpo(x: f32, y: f32, w: f32, h: f32) -> Option<[f32; 3]> {
    let (dx, dy) = ((x - w / 2.0) / (w / 2.0), y / h);
    // El frente es algo curvo: se corrige la altura según lo lejos que está del centro.
    let mut t = dy;
    let mut u = 0.0;
    for _ in 0..3 {
        u = dx / silueta(t.clamp(0.0, 1.0)).max(0.001);
        t = dy - 0.035 * u.min(1.0).powi(2) * (1.0 - t.clamp(0.0, 1.0)).powi(3);
    }
    if !(0.0..=1.0).contains(&t) || u.abs() > 1.0 {
        return None;
    }
    let lomo = 1.0 - u.abs().powf(2.6);
    let luz = (-((u + 0.28).powi(2) * 3.5 + (t - 0.30).powi(2) * 5.0)).exp();
    let g = 15.0 + 32.0 * lomo + 46.0 * luz - 12.0 * t;
    let mut c = [g * 0.94, g, g * 1.12, 1.0];

    // Filo de luz en el borde y reflejo del halo por la derecha.
    let filo = ((u.abs() - 0.93) / 0.07).clamp(0.0, 1.0).powi(2);
    sobre(&mut c, [98.0, 112.0, 132.0], filo * 0.75);
    sobre(&mut c, ACENTO, ((u - 0.70) / 0.30).clamp(0.0, 1.0).powi(3) * (0.35 * (1.0 - (t - 0.6).abs())).max(0.0));

    // Juntas: entre botones, hacia la palma y botones laterales.
    let linea = |d: f32| 1.0 - ((d.abs() - 1.1) / 0.8).clamp(0.0, 1.0);
    let s = (u + 1.0) / 2.0;
    let cruce = (t - 0.40 - 0.14 * s * (1.0 - s)) * h;
    sobre(&mut c, JUNTA, linea(cruce));
    sobre(&mut c, [120.0, 135.0, 155.0], linea(cruce - 2.6) * 0.22 * lomo);
    if cruce < 0.0 {
        sobre(&mut c, JUNTA, linea(x - w / 2.0));
    }
    let px = silueta(t) * w / 2.0;
    for (a, b) in [(0.31, 0.415), (0.43, 0.535)] {
        let d = caja(u * px, t * h, -0.925 * px, (a + b) / 2.0 * h, 0.06 * px, (b - a) / 2.0 * h, 0.035 * px);
        if d < 0.0 {
            sobre(&mut c, [52.0, 59.0, 71.0], 0.9);
        }
        sobre(&mut c, JUNTA, linea(d));
    }

    // Rueda y luz
    let (cx, cy) = (w / 2.0, 0.17 * h);
    if caja(x, y, cx, cy, w * 0.068, h * 0.088, w * 0.068) < 0.0 {
        c = [6.0, 8.0, 10.0, 1.0];
        let (mw, mh) = (w * 0.042, h * 0.068);
        if caja(x, y, cx, cy, mw, mh, mw * 0.8) < 0.0 {
            let giro = (1.0 - ((y - cy) / mh).powi(2)).max(0.0).sqrt();
            let surco = if ((y - cy) / mh * 9.0).rem_euclid(2.0) < 0.55 { 0.45 } else { 1.0 };
            let g = (22.0 + 66.0 * giro) * surco;
            c = [g * 0.92, g, g * 1.14, 1.0];
        }
    }
    let d = caja(x, y, cx, 0.325 * h, w * 0.022, h * 0.026, w * 0.022);
    sobre(&mut c, ACENTO, (-(d.max(0.0) / (w * 0.035))).exp() * 0.55);
    if d < 0.0 {
        c = [120.0, 226.0, 255.0, 1.0];
    }
    Some([c[0], c[1], c[2]])
}

/// Mouse centrado sobre su halo. Rellena `sal`, que mide `w`×`h` píxeles RGBA.
pub fn mouse(w: usize, h: usize) -> Vec<u8> {
    let (fw, fh) = (w as f32, h as f32);
    let alto = fh * 0.82;
    let (mw, x0, y0) = (alto * 0.53, (fw - alto * 0.53) / 2.0, (fh - alto) / 2.0);
    pintar(w, h, 3, |x, y| {
        let r = ((x - fw / 2.0) / (fw / 2.0)).hypot((y - fh / 2.0) / (fh / 2.0));
        let brillo = (1.0 - r).max(0.0);
        let mut c = [ACENTO[0], ACENTO[1], ACENTO[2], 0.50 * brillo.powi(3)];
        // Sombra suave bajo el mouse
        let d = caja(x, y - 10.0, fw / 2.0, fh / 2.0, mw * 0.46, alto * 0.49, mw * 0.44);
        sobre(&mut c, [0.0, 4.0, 8.0], 0.40 * (1.0 - d / (alto * 0.05)).clamp(0.0, 1.0).powi(2));
        if let Some(m) = cuerpo(x - x0, y - y0, mw, alto) {
            sobre(&mut c, m, 1.0);
        }
        c
    })
}

/// Foto del usuario (PNG) centrada en la misma imagen, con el halo detrás.
pub fn foto(datos: &[u8], w: usize, h: usize) -> Option<Vec<u8>> {
    let mut d = png::Decoder::new(std::io::Cursor::new(datos));
    d.set_transformations(png::Transformations::normalize_to_color8() | png::Transformations::ALPHA);
    let mut l = d.read_info().ok()?;
    let mut b = vec![0; l.output_buffer_size()?];
    let i = l.next_frame(&mut b).ok()?;
    let canales = i.color_type.samples();
    let (iw, ih) = (i.width as usize, i.height as usize);
    let (fw, fh) = (w as f32, h as f32);
    let escala = (fh * 0.86 / ih as f32).min(fw * 0.8 / iw as f32);
    let (x0, y0) = ((fw - iw as f32 * escala) / 2.0, (fh - ih as f32 * escala) / 2.0);
    Some(pintar(w, h, 3, |x, y| {
        let r = ((x - fw / 2.0) / (fw / 2.0)).hypot((y - fh / 2.0) / (fh / 2.0));
        let brillo = (1.0 - r).max(0.0);
        let mut c = [ACENTO[0], ACENTO[1], ACENTO[2], 0.50 * brillo.powi(3)];
        let (px, py) = ((x - x0) / escala, (y - y0) / escala);
        if px >= 0.0 && py >= 0.0 && (px as usize) < iw && (py as usize) < ih {
            let p = &b[(py as usize * iw + px as usize) * canales..][..canales];
            let (rgb, a) = match *p {
                [g, a] => ([g; 3], a),
                [r, g, b, a] => ([r, g, b], a),
                _ => return c,
            };
            sobre(&mut c, rgb.map(f32::from), a as f32 / 255.0);
        }
        c
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Guarda las imágenes para verlas: `VER=carpeta cargo test ver -- --ignored`.
    #[test]
    #[ignore]
    fn ver() {
        let t = std::time::Instant::now();
        crate::tiburon::grande(600, crate::tiburon::Carga::Normal(86));
        println!("tiburon: {:?}", t.elapsed());
        let dir = std::env::var("VER").unwrap();
        let guardar = |n: &str, w: usize, h: usize, b: Vec<u8>| {
            let f = std::fs::File::create(format!("{dir}/{n}.png")).unwrap();
            let mut e = png::Encoder::new(f, w as u32, h as u32);
            e.set_color(png::ColorType::Rgba);
            e.write_header().unwrap().write_image_data(&b).unwrap();
        };
        let t = std::time::Instant::now();
        guardar("mouse", 840, 840, mouse(840, 840));
        println!("mouse: {:?}", t.elapsed());
        use crate::tiburon::{Carga::*, grande, icono};
        for (n, c) in [("t_alta", Normal(86)), ("t_baja", Baja(15)), ("t_carga", Cargando(60)), ("t_sin", SinMouse)] {
            guardar(n, 460, 460, grande(460, c));
        }
        // Iconos a 16, 20, 24 y 32 px sobre barra oscura y clara, ampliados 6 veces
        let (w, h) = (8 * 200, 2 * 200);
        let mut hoja = vec![255u8; w * h * 4];
        for (k, c) in [Normal(86), Baja(15), Cargando(60), SinMouse].into_iter().enumerate() {
            for (j, n) in [16usize, 32].into_iter().enumerate() {
                let p = icono(n, c);
                for f in 0..2 {
                    for y in 0..200 {
                        for x in 0..200 {
                            let (u, v) = (x * n / 192, y * n / 192);
                            let fondo = if f == 0 { 32.0 } else { 238.0 };
                            let o = ((f * 200 + y) * w + (k * 2 + j) * 200 + x) * 4;
                            for i in 0..3 {
                                let (s, a) = if u < n && v < n {
                                    (p[(v * n + u) * 4 + 2 - i] as f32, p[(v * n + u) * 4 + 3] as f32 / 255.0)
                                } else { (0.0, 0.0) };
                                hoja[o + i] = (s * a + fondo * (1.0 - a)) as u8;
                            }
                        }
                    }
                }
            }
        }
        guardar("t_iconos", w, h, hoja);
    }
}
