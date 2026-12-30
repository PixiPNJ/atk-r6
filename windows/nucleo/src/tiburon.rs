//! El tiburón del icono de la app, sosteniendo una batería con la carga del mouse.
//! Se dibuja en las mismas coordenadas (256×256) que datos/io.github.PixiPNJ.AtkR6.svg.
use crate::dibujo::{ACENTO, Color, ROJO, caja, pintar, sobre};

const AZUL: [f32; 3] = [11.0, 37.0, 69.0];
const ALETA: [f32; 3] = [205.0, 220.0, 234.0];

/// Lo que muestra la batería.
#[derive(Clone, Copy, PartialEq)]
pub enum Carga {
    SinMouse,
    Normal(u8),
    Baja(u8),
    Cargando(u8),
}

/// Contorno cerrado, con las curvas ya convertidas en segmentos.
struct Forma {
    puntos: Vec<[f32; 2]>,
    limites: [f32; 4],
}

impl Forma {
    fn nueva(inicio: [f32; 2], curvas: &[[f32; 6]]) -> Self {
        let (mut p, mut v) = (inicio, vec![inicio]);
        for c in curvas {
            for k in 1..=10 {
                let t = k as f32 / 10.0;
                let u = 1.0 - t;
                let punto = |i: usize| {
                    u * u * u * p[i] + 3.0 * u * u * t * c[i] + 3.0 * u * t * t * c[2 + i] + t * t * t * c[4 + i]
                };
                v.push([punto(0), punto(1)]);
            }
            p = [c[4], c[5]];
        }
        Self::con(v)
    }

    fn con(puntos: Vec<[f32; 2]>) -> Self {
        let mut l = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in &puntos {
            l = [l[0].min(p[0]), l[1].min(p[1]), l[2].max(p[0]), l[3].max(p[1])];
        }
        Self { puntos, limites: l }
    }

    fn espejo(&self) -> Self {
        Self::con(self.puntos.iter().map(|p| [256.0 - p[0], p[1]]).collect())
    }

    /// Distancia al borde, negativa por dentro. Lejos de la forma devuelve solo un valor grande.
    fn distancia(&self, x: f32, y: f32) -> f32 {
        let [x0, y0, x1, y1] = self.limites;
        if x < x0 - 8.0 || x > x1 + 8.0 || y < y0 - 8.0 || y > y1 + 8.0 {
            return f32::MAX;
        }
        let (mut d, mut dentro) = (f32::MAX, false);
        for (i, a) in self.puntos.iter().enumerate() {
            let b = self.puntos[(i + 1) % self.puntos.len()];
            let (ex, ey, px, py) = (b[0] - a[0], b[1] - a[1], x - a[0], y - a[1]);
            let t = ((px * ex + py * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
            let (dx, dy) = (px - ex * t, py - ey * t);
            d = d.min(dx * dx + dy * dy);
            if (a[1] > y) != (b[1] > y) && px < ex * py / ey {
                dentro = !dentro;
            }
        }
        if dentro { -d.sqrt() } else { d.sqrt() }
    }
}

fn mezcla(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Imagen de `n`×`n` en RGBA. `icono` la simplifica para que se lea a 16 píxeles.
fn dibujar(n: usize, carga: Carga, icono: bool) -> Vec<u8> {
    let cuerpo = Forma::nueva([128.0, 34.0], &[
        [160.0, 34.0, 176.0, 52.0, 177.0, 84.0],
        [177.0, 104.0, 173.0, 112.0, 174.0, 132.0],
        [176.0, 168.0, 160.0, 200.0, 128.0, 200.0],
        [96.0, 200.0, 80.0, 168.0, 82.0, 132.0],
        [83.0, 112.0, 79.0, 104.0, 79.0, 84.0],
        [80.0, 52.0, 96.0, 34.0, 128.0, 34.0],
    ]);
    let cola = Forma::nueva([128.0, 178.0], &[
        [122.0, 200.0, 104.0, 214.0, 88.0, 222.0],
        [106.0, 226.0, 120.0, 224.0, 128.0, 214.0],
        [136.0, 224.0, 150.0, 226.0, 168.0, 222.0],
        [152.0, 214.0, 134.0, 200.0, 128.0, 178.0],
    ]);
    // Las aletas salen de los hombros y se cierran por delante de la batería.
    let izquierda = Forma::nueva([90.0, 106.0], &[
        [66.0, 106.0, 48.0, 122.0, 46.0, 145.0],
        [46.0, 157.0, 58.0, 163.0, 68.0, 155.0],
        [70.0, 143.0, 78.0, 134.0, 92.0, 128.0],
    ]);
    let derecha = izquierda.espejo();

    let (nivel, color) = match carga {
        Carga::SinMouse => (0.0, [0.0; 3]),
        Carga::Normal(b) | Carga::Cargando(b) => (b as f32 / 100.0, ACENTO),
        Carga::Baja(b) => (b as f32 / 100.0, ROJO),
    };
    let baja = matches!(carga, Carga::Baja(_));
    let sin = carga == Carga::SinMouse;
    // En el icono la batería ocupa más y los bordes son más gruesos.
    let (cy, mw, mh, marco, borde) = if icono { (152.0, 78.0, 38.0, 11.0, 5.0) } else { (152.0, 86.0, 30.0, 5.0, 1.8) };
    let caja_color = if baja { ROJO } else { [58.0, 92.0, 130.0] };
    let escala = if icono { 196.0 } else { 236.0 } / n as f32;
    let centro = n as f32 / 2.0;

    pintar(n, n, if icono { 6 } else { 3 }, |px, py| {
        let (x, y) = (128.0 + (px - centro) * escala, 130.0 + (py - centro) * escala);
        let mut c: Color = [0.0; 4];
        if !icono {
            let r = (px - centro).hypot(py - centro) / centro;
            c = [ACENTO[0], ACENTO[1], ACENTO[2], 0.5 * (1.0 - r).max(0.0).powi(2)];
        }
        let linea = |d: f32, g: f32| d.abs() < g;
        let mut pieza = |d: f32, relleno: [f32; 3]| {
            if d < borde {
                c = [relleno[0], relleno[1], relleno[2], 1.0];
                if d > -borde * 0.4 {
                    let b = if icono { [58.0, 84.0, 112.0] } else { [142.0, 168.0, 194.0] };
                    c = [b[0], b[1], b[2], 1.0];
                }
            }
        };
        let aleta = mezcla([227.0, 237.0, 246.0], [169.0, 191.0, 213.0], (y - 108.0) / 70.0);
        pieza(cola.distancia(x, y), mezcla(ALETA, [169.0, 191.0, 213.0], (y - 190.0) / 35.0));
        let dc = cuerpo.distancia(x, y);
        pieza(dc, mezcla([255.0; 3], [195.0, 211.0, 228.0], ((x - 90.0) / 90.0 + (y - 34.0) / 166.0) / 2.0 - 0.2));

        if dc < 0.0 {
            if !icono {
                let curva = 108.0 + 8.0 * (1.0 - ((x - 128.0) / 47.0).powi(2));
                if (x - 128.0).abs() < 1.7 && y < curva || (y - curva).abs() < 1.7 {
                    sobre(&mut c, [159.0, 180.0, 202.0], 1.0);
                }
                for ox in [93.0f32, 163.0] {
                    if ((x - ox) / 7.0).hypot((y - 97.0) / 4.5) < 1.0 {
                        sobre(&mut c, [255.0, 159.0, 178.0], 0.75);
                    }
                }
            }
            // La rueda del mouse, en la frente
            let g = if icono { 1.25 } else { 1.0 };
            let ry = if icono { 62.0 } else { 69.0 };
            if caja(x, y, 128.0, ry, 11.0 * g, 21.0, 11.0 * g) < 0.0 {
                c = [AZUL[0], AZUL[1], AZUL[2], 1.0];
                if !icono && !sin && caja(x, y, 128.0, ry, 6.0, 15.0, 6.0) < 0.0 {
                    c = [25.0, 195.0, 247.0, 1.0];
                }
            }
            for (lado, ox) in [(-1.0, 99.0f32), (1.0, 157.0)] {
                let d = (x - ox).hypot(y - 82.0);
                let ojo = if sin && !icono {
                    // Dormido: solo la línea del párpado
                    linea(d - 8.0, 1.8) && y > 83.0
                } else {
                    d < if icono { 12.0 } else { 8.5 }
                };
                if ojo {
                    c = [AZUL[0], AZUL[1], AZUL[2], 1.0];
                }
                if !icono && !sin && (x - ox - 3.0).hypot(y - 79.0) < 3.0 {
                    c = [255.0, 255.0, 255.0, 1.0];
                }
                // Cejas de preocupación con la batería baja
                if baja && !icono && (x - ox).abs() < 9.0 && linea(y - 66.0 - lado * (x - ox) * 0.45, 2.0) {
                    c = [AZUL[0], AZUL[1], AZUL[2], 1.0];
                }
            }
        }

        // Batería: borne, marco, fondo y carga
        let d = caja(x, y, 128.0, cy, mw, mh, 12.0);
        if caja(x, y, 128.0 + mw + 4.0, cy, 7.0, mh * 0.42, 4.0) < 0.0 || d < 0.0 {
            c = [caja_color[0], caja_color[1], caja_color[2], 1.0];
        }
        if d < -marco {
            let hueco = if baja { [112.0, 26.0, 30.0] } else { [232.0, 240.0, 247.0] };
            c = [hueco[0], hueco[1], hueco[2], 1.0];
            if sin {
                c = [176.0, 188.0, 201.0, 1.0];
            }
            let (x0, x1) = (128.0 - mw + marco, 128.0 + mw - marco);
            if !sin && x < x0 + (x1 - x0) * nivel.clamp(0.10, 1.0) {
                c = [color[0], color[1], color[2], 1.0];
                if !icono {
                    sobre(&mut c, [255.0; 3], 0.28 * ((cy - y) / mh).clamp(0.0, 1.0));
                }
            }
        }
        if matches!(carga, Carga::Cargando(_)) {
            let k = if icono { 1.5 } else { 1.0 };
            let (u, v) = ((x - 128.0) / k, (y - cy) / k);
            let rayo = |u: f32, v: f32| (-19.0..=3.0).contains(&v) && (u - (-v * 0.45 - 1.0)).abs() < 5.5 - (v + 19.0) * 0.02
                || (-3.0..=19.0).contains(&v) && (u - (-v * 0.45 + 1.0)).abs() < 5.5 * (1.0 - (v + 3.0) / 23.0) + 0.6;
            if rayo(u, v) {
                c = [AZUL[0], AZUL[1], AZUL[2], 1.0];
            }
        }
        if !icono {
            let mut pieza = |d: f32| {
                if d < 1.8 {
                    let b = if d > -0.7 { [142.0, 168.0, 194.0] } else { aleta };
                    c = [b[0], b[1], b[2], 1.0];
                }
            };
            pieza(izquierda.distancia(x, y));
            pieza(derecha.distancia(x, y));
        } else {
            // A 16 píxeles las aletas son dos manitas a los lados
            for s in [-1.0f32, 1.0] {
                let d = ((x - 128.0 - s * 78.0) / 14.0).hypot((y - cy + 14.0) / 24.0);
                if d < 1.0 {
                    let b = if d > 0.72 { [58.0, 84.0, 112.0] } else { [236.0, 243.0, 249.0] };
                    c = [b[0], b[1], b[2], 1.0];
                }
            }
        }
        if sin {
            let g = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
            c = [g * 0.80, g * 0.84, g * 0.90, c[3]];
        }
        c
    })
}

/// Icono junto al reloj, en BGRA.
pub fn icono(n: usize, carga: Carga) -> Vec<u8> {
    let mut b = dibujar(n, carga, true);
    b.chunks_mut(4).for_each(|p| p.swap(0, 2));
    b
}

/// Dibujo grande para la ventana, en RGBA.
pub fn grande(n: usize, carga: Carga) -> Vec<u8> {
    dibujar(n, carga, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colores_de_la_bateria() {
        // Un punto cerca del extremo izquierdo de la batería y otro cerca del derecho
        for n in [16, 20, 24, 32, 48] {
            let en = |c, x: f32| {
                let p = icono(n, c);
                let px = |v: f32, m: f32| (((v - m) / 196.0 + 0.5) * n as f32) as usize;
                let i = (px(158.0, 130.0) * n + px(x, 128.0)) * 4;
                [p[i + 2] as i32, p[i + 1] as i32, p[i] as i32]
            };
            let (azul, rojo) = (|c: [i32; 3]| c[2] > c[0] + 100, |c: [i32; 3]| c[0] > c[2] + 90);
            assert!(azul(en(Carga::Normal(90), 100.0)) && azul(en(Carga::Normal(90), 150.0)), "{n}");
            assert!(!azul(en(Carga::Normal(30), 160.0)), "{n}");
            assert!(rojo(en(Carga::Baja(20), 72.0)), "{n}");
            assert!(!azul(en(Carga::SinMouse, 100.0)) && !rojo(en(Carga::SinMouse, 100.0)), "{n}");
        }
    }
}
