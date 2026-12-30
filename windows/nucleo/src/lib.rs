//! Parte en Rust de AtkR6 para Windows. La interfaz (en Blood) la usa con funciones de C.
mod actualizar;
mod ajustes;
mod bandeja;
mod bateria;
mod dibujo;
// Compartido con la versión de Linux, que usa alguna función que aquí no hace falta.
#[allow(dead_code)]
#[path = "../../../src/protocolo.rs"]
mod protocolo;
mod medidor;
mod tiburon;
mod trabajo;

use protocolo::{Cambio, MAX_NIVELES, conexion};
use serde_json::json;
use std::sync::atomic::Ordering;
use std::{ptr, slice};
use trabajo::{Orden, datos, pedir};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Resumen que la interfaz lee varias veces por segundo. Mismo orden que en `nucleo.blood`.
#[repr(C)]
#[derive(Default)]
pub struct Resumen {
    conexion: i32, // 0 = ninguna, 1 = cable, 2 = receptor
    trabajando: i32,
    dormido: i32,
    fallo: i32,
    cambios: i32,
    bateria: i32,
    cargando: i32,
    minutos: i32, // -1 = aún sin calcular
    perfil: i32,
    hz: i32,
    hz_maximo: i32,
    coincide: i32,
    activo: i32,
    total: i32,
    dpi0: i32,
    dpi1: i32,
    dpi2: i32,
    dpi3: i32,
    dpi4: i32,
    dpi5: i32,
    actualizar: i32,
    avance: i32,
    midiendo: i32,
    medido: i32, // lecturas por segundo; -1 = sin medir
}

/// 0 = mostrar la ventana, 1 = empezar oculta, 2 = ya estaba abierta (hay que salir).
#[unsafe(no_mangle)]
pub extern "C" fn atk_iniciar() -> i32 {
    let hay = |a: &str| std::env::args().skip(1).any(|x| x == a);
    protocolo::SIMULADO.store(hay("--simulado"), Ordering::Relaxed);
    if !bandeja::unica() {
        return 2;
    }
    bandeja::iniciar();
    trabajo::iniciar();
    hay("--oculto") as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_terminar() {
    bandeja::quitar();
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_evento() -> i32 {
    bandeja::evento()
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_resumen(r: &mut Resumen) {
    *r = datos(|d| {
        let mut r = Resumen {
            trabajando: d.trabajando as i32,
            dormido: d.dormido as i32,
            fallo: d.fallo as i32,
            cambios: d.cambios as i32,
            minutos: d.minutos.map_or(-1, |m| m as i32),
            ..Default::default()
        };
        if let Some(e) = &d.estado {
            let n = |i: usize| e.niveles.get(i).map_or(0, |n| n[0] as i32);
            r = Resumen {
                conexion: if e.pid == protocolo::CABLE { 1 } else { 2 },
                bateria: e.bateria as i32,
                cargando: e.cargando as i32,
                perfil: e.perfil as i32,
                hz: e.hz.unwrap_or(0) as i32,
                hz_maximo: protocolo::hz_validos(e.pid).last().map_or(0, |h| *h as i32),
                coincide: e.firmware_coincide() as i32,
                activo: e.activo as i32,
                total: e.niveles.len().min(MAX_NIVELES) as i32,
                dpi0: n(0),
                dpi1: n(1),
                dpi2: n(2),
                dpi3: n(3),
                dpi4: n(4),
                dpi5: n(5),
                ..r
            };
        }
        r
    });
    actualizar::estado(|e| (r.actualizar, r.avance) = (e.fase, e.avance));
    let (midiendo, medido) = medidor::estado();
    (r.midiendo, r.medido) = (midiendo as i32, medido);
}

/// Copia un texto UTF-8 en `sal` y devuelve cuántos bytes ocupa.
///
/// # Safety
/// `sal` debe apuntar a `cap` bytes escribibles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atk_texto(cual: i32, sal: *mut u8, cap: usize) -> i32 {
    let e = |f: fn(&protocolo::Estado) -> String| datos(|d| d.estado.as_ref().map_or(String::new(), f));
    let t = match cual {
        0 => datos(|d| d.mensaje.clone()),
        1 => e(|e| conexion(e.pid).into()),
        2 => e(|e| e.firmware.clone()),
        3 => e(|e| e.receptor.clone().unwrap_or_default()),
        4 => actualizar::VERSION.into(),
        5 => actualizar::estado(|e| e.oferta.as_ref().map_or(String::new(), |o| o.version.clone())),
        6 => actualizar::estado(|e| e.mensaje.clone()),
        _ => String::new(),
    };
    let mut n = t.len().min(cap);
    while !t.is_char_boundary(n) {
        n -= 1;
    }
    // SAFETY: `n` no pasa de `cap` y los búferes no se solapan.
    unsafe { ptr::copy_nonoverlapping(t.as_ptr(), sal, n) };
    n as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_leer() {
    pedir(Orden::Leer);
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_hz(hz: i32) {
    medidor::olvidar();
    pedir(Orden::Cambiar(Cambio::Hz(hz.max(0) as u32)));
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_nivel(n: i32) {
    pedir(Orden::Cambiar(Cambio::Activo(n.max(0) as usize)));
}

/// # Safety
/// `v` debe apuntar a `n` valores.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atk_dpi(v: *const i32, n: usize) {
    // SAFETY: lo garantiza quien llama; el protocolo valida cantidad y valores antes de enviar.
    let v = if v.is_null() { &[] } else { unsafe { slice::from_raw_parts(v, n) } };
    let niveles = v.iter().map(|x| u16::try_from(*x).unwrap_or(0)).map(|x| [x, x]).collect();
    pedir(Orden::Cambiar(Cambio::Dpi(niveles)));
}

/// Ajustes: 0 = quedarse junto al reloj al cerrar, 1 = arrancar con Windows, 2 = buscar actualizaciones.
#[unsafe(no_mangle)]
pub extern "C" fn atk_ajuste(cual: i32) -> i32 {
    (match cual {
        0 => ajustes::leer("cerrar_a_bandeja") == json!(true),
        1 => ajustes::arranque(),
        2 => ajustes::leer("buscar_actualizaciones") != json!(false),
        _ => false,
    }) as i32
}

#[unsafe(no_mangle)]
pub extern "C" fn atk_poner_ajuste(cual: i32, si: i32) -> i32 {
    let si = si != 0;
    (match cual {
        0 => ajustes::guardar("cerrar_a_bandeja", json!(si)),
        1 => ajustes::poner_arranque(si),
        2 => ajustes::guardar("buscar_actualizaciones", json!(si)),
        _ => false,
    }) as i32
}

/// 0 = buscar ahora, 1 = descargar e instalar, 2 = posponer un día.
#[unsafe(no_mangle)]
pub extern "C" fn atk_actualizar(accion: i32) {
    match accion {
        0 => actualizar::buscar(true),
        1 => actualizar::instalar(),
        _ => actualizar::posponer(),
    }
}

/// Dibuja el mouse (o la foto del usuario, %APPDATA%\AtkR6\mouse.png) en `sal`, RGBA.
///
/// # Safety
/// `sal` debe apuntar a `cap` bytes escribibles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atk_imagen(sal: *mut u8, cap: usize, w: i32, h: i32) -> i32 {
    let (w, h) = (w.clamp(1, 4096) as usize, h.clamp(1, 4096) as usize);
    if sal.is_null() || cap != w * h * 4 {
        return 0;
    }
    let foto = ajustes::carpeta().and_then(|c| std::fs::read(c.join("mouse.png")).ok());
    let b = foto.and_then(|f| dibujo::foto(&f, w, h)).unwrap_or_else(|| dibujo::mouse(w, h));
    // SAFETY: `b` mide exactamente `cap` bytes.
    unsafe { ptr::copy_nonoverlapping(b.as_ptr(), sal, cap) };
    1
}

/// Cuenta durante unos segundos las lecturas que llegan del mouse.
#[unsafe(no_mangle)]
pub extern "C" fn atk_medir() {
    medidor::medir();
}

/// Dibuja el tiburón con la batería actual en `sal`, de `n`×`n` píxeles RGBA.
///
/// # Safety
/// `sal` debe apuntar a `cap` bytes escribibles.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn atk_tiburon(sal: *mut u8, cap: usize, n: i32) -> i32 {
    let n = n.clamp(1, 4096) as usize;
    if sal.is_null() || cap != n * n * 4 {
        return 0;
    }
    let b = tiburon::grande(n, trabajo::resumen().0);
    // SAFETY: `b` mide exactamente `cap` bytes.
    unsafe { ptr::copy_nonoverlapping(b.as_ptr(), sal, cap) };
    1
}

/// Abre en el navegador uno de los enlaces fijos de la app.
#[unsafe(no_mangle)]
pub extern "C" fn atk_enlace(cual: i32) {
    let repo = env!("CARGO_PKG_REPOSITORY");
    let url = ancho(&if cual == 0 { repo.to_owned() } else { format!("{repo}/issues") });
    // SAFETY: las cadenas terminan en cero y viven durante la llamada.
    unsafe {
        ShellExecuteW(ptr::null_mut(), ancho("open").as_ptr(), url.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL)
    };
}

#[cfg(test)]
mod tests {
    /// Necesita el mouse real: `cargo test mouse_real -- --ignored --nocapture`. Solo lee.
    #[test]
    #[ignore]
    fn mouse_real() {
        println!("{:?}", super::protocolo::leer());
    }
}
