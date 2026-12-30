//! Ajustes del usuario (%APPDATA%\AtkR6\ajustes.json) y arranque con Windows (registro).
use crate::ancho;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::{fs, ptr};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};

static MEMORIA: Mutex<Option<Map<String, Value>>> = Mutex::new(None);

pub fn carpeta() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("AtkR6"))
}

fn con<T>(f: impl FnOnce(&mut Map<String, Value>) -> T) -> T {
    let mut m = MEMORIA.lock().unwrap_or_else(|e| e.into_inner());
    f(m.get_or_insert_with(|| {
        let texto = carpeta().and_then(|c| fs::read(c.join("ajustes.json")).ok());
        texto.and_then(|t| serde_json::from_slice(&t).ok()).unwrap_or_default()
    }))
}

pub fn leer(clave: &str) -> Value {
    con(|m| m.get(clave).cloned().unwrap_or(Value::Null))
}

/// Guarda en un archivo temporal y lo renombra, para no dejarlo a medias.
pub fn guardar(clave: &str, valor: Value) -> bool {
    con(|m| {
        m.insert(clave.into(), valor);
        let Some(c) = carpeta() else { return false };
        let (tmp, fin) = (c.join("ajustes.tmp"), c.join("ajustes.json"));
        let datos = serde_json::to_vec_pretty(m).unwrap_or_default();
        fs::create_dir_all(&c).and_then(|()| fs::write(&tmp, datos)).and_then(|()| fs::rename(tmp, fin)).is_ok()
    })
}

const CLAVE_RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NOMBRE: &str = "AtkR6";

fn orden_arranque() -> Option<String> {
    Some(format!("\"{}\" --oculto", std::env::current_exe().ok()?.display()))
}

/// Verdadero solo si el registro apunta a este mismo programa.
pub fn arranque() -> bool {
    let mut b = [0u16; 1024];
    let mut n = size_of_val(&b) as u32;
    // SAFETY: `n` indica el tamaño real de `b` en bytes.
    let r = unsafe {
        let (clave, nombre) = (ancho(CLAVE_RUN), ancho(NOMBRE));
        RegGetValueW(
            HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), RRF_RT_REG_SZ,
            ptr::null_mut(), b.as_mut_ptr().cast(), &mut n,
        )
    };
    let fin = b.iter().position(|c| *c == 0).unwrap_or(0);
    r == 0 && Some(String::from_utf16_lossy(&b[..fin])) == orden_arranque()
}

pub fn poner_arranque(si: bool) -> bool {
    let (clave, nombre) = (ancho(CLAVE_RUN), ancho(NOMBRE));
    // SAFETY: las cadenas terminan en cero y viven durante la llamada.
    unsafe {
        if !si {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr());
        } else if let Some(v) = orden_arranque().map(|o| ancho(&o)) {
            let n = size_of_val(&v[..]) as u32;
            RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), REG_SZ, v.as_ptr().cast(), n);
        }
    }
    arranque() == si
}
