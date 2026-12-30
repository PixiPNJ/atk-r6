//! Busca versiones nuevas en GitHub y, si el usuario acepta, descarga y ejecuta el instalador.
//! Solo se usa HTTPS, solo el repositorio oficial y solo si el SHA-256 coincide con el publicado.
use crate::{ajustes, ancho, protocolo::Res};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::{fs, ptr};
use windows_sys::Win32::Networking::WinHttp::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const ARCHIVO: &str = "AtkR6-windows-x86_64.exe";
const DESCARGAS: &str = "https://github.com/PixiPNJ/atk-r6/releases/download/";
const CONSULTA: &str = "https://api.github.com/repos/PixiPNJ/atk-r6/releases/latest";
const CADA: Duration = Duration::from_secs(24 * 3600);
const MAXIMO: usize = 200 << 20;

pub const NADA: i32 = 0;
pub const BUSCANDO: i32 = 1;
pub const DISPONIBLE: i32 = 2;
pub const DESCARGANDO: i32 = 3;
pub const FALLO: i32 = 4;
pub const AL_DIA: i32 = 5;
pub const LISTA: i32 = 6; // el instalador ya está en marcha: la app debe cerrarse

#[derive(Clone, Debug, PartialEq)]
pub struct Oferta {
    pub version: String,
    url: String,
    sha256: String,
}

pub struct Estado {
    pub fase: i32,
    pub avance: i32,
    pub oferta: Option<Oferta>,
    pub mensaje: String,
    revisado: Option<Instant>,
}

static ESTADO: Mutex<Estado> =
    Mutex::new(Estado { fase: NADA, avance: 0, oferta: None, mensaje: String::new(), revisado: None });

pub fn estado<T>(f: impl FnOnce(&mut Estado) -> T) -> T {
    f(&mut ESTADO.lock().unwrap_or_else(|e| e.into_inner()))
}

fn numeros(v: &str) -> Option<[u32; 3]> {
    let mut p = v.strip_prefix('v').unwrap_or(v).split('.').map(|x| x.parse().ok());
    let r = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(r)
}

/// Interpreta la respuesta de GitHub. `None` si no hay nada más nuevo para Windows.
fn elegir(r: &Value, actual: &str) -> Option<Oferta> {
    let version = r["tag_name"].as_str()?.trim_start_matches('v').to_owned();
    if numeros(&version)? <= numeros(actual)? {
        return None;
    }
    let a = r["assets"].as_array()?.iter().find(|a| a["name"] == ARCHIVO)?;
    let url = a["browser_download_url"].as_str().filter(|u| u.starts_with(DESCARGAS))?;
    let sha = a["digest"].as_str()?.strip_prefix("sha256:")?.to_ascii_lowercase();
    let valido = sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit());
    valido.then(|| Oferta { version, url: url.into(), sha256: sha })
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Lo llama el hilo de trabajo cada segundo; busca al abrir y luego una vez al día.
pub fn revisar_si_toca() {
    let vencida = estado(|e| e.revisado.is_none_or(|r| r.elapsed() >= CADA));
    if vencida && ajustes::leer("buscar_actualizaciones") != json!(false) {
        buscar(false);
    }
}

pub fn buscar(manual: bool) {
    let libre = estado(|e| {
        let libre = !matches!(e.fase, BUSCANDO | DESCARGANDO | LISTA);
        if libre {
            e.revisado = Some(Instant::now());
            e.fase = if manual { BUSCANDO } else { NADA };
        }
        libre
    });
    if !libre {
        return;
    }
    std::thread::spawn(move || {
        let r = obtener(CONSULTA, 4 << 20, |_| {})
            .and_then(|b| serde_json::from_slice::<Value>(&b).map_err(|_| "Respuesta no válida de GitHub.".into()));
        let pospuesta = !manual && ajustes::leer("posponer_hasta").as_u64().is_some_and(|t| t > ahora());
        estado(|e| match r.map(|v| elegir(&v, VERSION)) {
            Ok(Some(o)) => {
                e.oferta = Some(o);
                e.fase = if pospuesta { NADA } else { DISPONIBLE };
            }
            Ok(None) => (e.fase, e.oferta) = (if manual { AL_DIA } else { NADA }, None),
            Err(m) if manual => (e.fase, e.mensaje) = (FALLO, m),
            Err(_) => e.fase = NADA, // sin internet no se molesta a nadie
        });
    });
}

/// Vuelve a avisar pasado un día.
pub fn posponer() {
    ajustes::guardar("posponer_hasta", json!(ahora() + CADA.as_secs()));
    estado(|e| e.fase = NADA);
}

pub fn instalar() {
    let Some(o) = estado(|e| {
        let o = e.oferta.clone().filter(|_| !matches!(e.fase, DESCARGANDO | LISTA))?;
        (e.fase, e.avance) = (DESCARGANDO, 0);
        Some(o)
    }) else {
        return;
    };
    std::thread::spawn(move || {
        let r = descargar(&o);
        estado(|e| match r {
            Ok(()) => e.fase = LISTA,
            Err(m) => (e.fase, e.mensaje) = (FALLO, m),
        });
    });
}

fn descargar(o: &Oferta) -> Res<()> {
    let b = obtener(&o.url, MAXIMO, |p| estado(|e| e.avance = p))?;
    let sha: String = Sha256::digest(&b).iter().map(|x| format!("{x:02x}")).collect();
    if sha != o.sha256 {
        return Err("La descarga no coincide con la publicada; no se instaló nada.".into());
    }
    let dir = ajustes::carpeta().ok_or("No encuentro tu carpeta de datos.")?;
    let ruta = dir.join(format!("AtkR6-{}.exe", o.version));
    fs::create_dir_all(&dir).and_then(|()| fs::write(&ruta, &b)).map_err(|e| format!("No pude guardar la descarga: {e}"))?;
    let pid = std::process::id().to_string();
    std::process::Command::new(&ruta)
        .args(["/actualizar", &pid])
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No pude abrir el instalador: {e}"))
}

struct Asa(*mut c_void);

impl Drop for Asa {
    fn drop(&mut self) {
        // SAFETY: cada asa se cierra una sola vez.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn asa(p: *mut c_void) -> Res<Asa> {
    if p.is_null() { Err(sin_red()) } else { Ok(Asa(p)) }
}

fn sin_red() -> String {
    "No pude conectar con GitHub. Revisa tu conexión a internet.".into()
}

/// Descarga por HTTPS. WinHTTP valida el certificado y no acepta pasar de HTTPS a HTTP.
fn obtener(url: &str, maximo: usize, avance: impl Fn(i32)) -> Res<Vec<u8>> {
    let (servidor, ruta) = url.strip_prefix("https://").and_then(|r| r.split_once('/')).ok_or_else(sin_red)?;
    let (agente, servidor, ruta, get) = (ancho("AtkR6"), ancho(servidor), ancho(&format!("/{ruta}")), ancho("GET"));
    let nulo = ptr::null();
    // SAFETY: las cadenas terminan en cero y las asas siguen abiertas mientras se usan.
    unsafe {
        let sesion = asa(WinHttpOpen(agente.as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, nulo, nulo, 0))?;
        WinHttpSetTimeouts(sesion.0, 10_000, 10_000, 15_000, 30_000);
        let con = asa(WinHttpConnect(sesion.0, servidor.as_ptr(), INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let p = asa(WinHttpOpenRequest(con.0, get.as_ptr(), ruta.as_ptr(), nulo, nulo, ptr::null(), WINHTTP_FLAG_SECURE))?;
        if WinHttpSendRequest(p.0, nulo, 0, ptr::null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(p.0, ptr::null_mut()) == 0
        {
            return Err(sin_red());
        }
        let numero = |que: u32| {
            let (mut v, mut n) = (0u32, 4u32);
            let q = que | WINHTTP_QUERY_FLAG_NUMBER;
            (WinHttpQueryHeaders(p.0, q, nulo, (&raw mut v).cast(), &mut n, ptr::null_mut()) != 0).then_some(v)
        };
        match numero(WINHTTP_QUERY_STATUS_CODE) {
            Some(200) => {}
            Some(c) => return Err(format!("GitHub respondió con el error {c}. Inténtalo más tarde.")),
            None => return Err(sin_red()),
        }
        let total = numero(WINHTTP_QUERY_CONTENT_LENGTH).map(|n| n as usize);
        let (mut sal, mut b) = (vec![], vec![0u8; 64 << 10]);
        loop {
            let mut n = 0;
            if WinHttpReadData(p.0, b.as_mut_ptr().cast(), b.len() as u32, &mut n) == 0 {
                return Err("La descarga se interrumpió.".into());
            }
            if n == 0 {
                break;
            }
            sal.extend_from_slice(&b[..n as usize]);
            if sal.len() > maximo {
                return Err("La descarga es más grande de lo esperado.".into());
            }
            if let Some(t) = total.filter(|t| *t > 0) {
                avance((sal.len() * 100 / t).min(100) as i32);
            }
        }
        if total.is_some_and(|t| t != sal.len()) {
            return Err("La descarga se interrumpió.".into());
        }
        Ok(sal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respuesta(tag: &str, nombre: &str, url: &str, digest: &str) -> Value {
        json!({"tag_name": tag, "assets": [{"name": nombre, "browser_download_url": url, "digest": digest}]})
    }

    #[test]
    fn solo_ofertas_validas() {
        let url = format!("{DESCARGAS}v0.2.0/{ARCHIVO}");
        let sha = format!("sha256:{}", "ab".repeat(32));
        let o = elegir(&respuesta("v0.2.0", ARCHIVO, &url, &sha), "0.1.2").unwrap();
        assert_eq!((o.version.as_str(), o.sha256.len()), ("0.2.0", 64));
        assert!(elegir(&respuesta("v0.10.0", ARCHIVO, &url, &sha), "0.9.0").is_some());
        for (tag, nombre, u, d) in [
            ("v0.1.2", ARCHIVO, url.as_str(), sha.as_str()),       // la misma
            ("v0.1.1", ARCHIVO, &url, &sha),                       // anterior
            ("v0.2.0", "AtkR6-x86_64.AppImage", &url, &sha),       // no es de Windows
            ("v0.2.0", ARCHIVO, "https://otro.example/x.exe", &sha), // otro sitio
            ("v0.2.0", ARCHIVO, &url, "sha256:zz"),                // sin huella válida
            ("v0.2.0", ARCHIVO, &url, ""),
            ("rara", ARCHIVO, &url, &sha),
        ] {
            assert_eq!(elegir(&respuesta(tag, nombre, u, d), "0.1.2"), None, "{tag} {nombre} {u} {d}");
        }
    }

    /// Consulta GitHub de verdad: `cargo test github -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn github() {
        let b = obtener(CONSULTA, 4 << 20, |_| {}).unwrap();
        let v: Value = serde_json::from_slice(&b).unwrap();
        println!("{} -> {:?}", v["tag_name"], elegir(&v, VERSION));
        assert!(obtener("https://github.com/PixiPNJ/atk-r6/no-existe", 1 << 20, |_| {}).is_err());
    }
}
