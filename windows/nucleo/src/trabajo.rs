//! Hilo que habla con el mouse, para no congelar la ventana.
use crate::bateria::{BAJA, Estimador};
use crate::tiburon::Carga;
use crate::protocolo::{self, Cambio, Estado};
use crate::{actualizar, ajustes, bandeja};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

pub enum Orden {
    Leer,
    Cambiar(Cambio),
}

#[derive(Default)]
pub struct Datos {
    pub estado: Option<Estado>,
    pub dormido: bool,
    pub trabajando: bool,
    pub minutos: Option<u32>,
    pub mensaje: String,
    pub fallo: bool,   // el mensaje es un error
    pub cambios: u32,  // sube con cada cambio guardado o rechazado
}

static DATOS: Mutex<Option<Datos>> = Mutex::new(None);
static ORDENES: OnceLock<Sender<Orden>> = OnceLock::new();

pub fn datos<T>(f: impl FnOnce(&mut Datos) -> T) -> T {
    let mut g: MutexGuard<_> = DATOS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Datos::default))
}

pub fn pedir(o: Orden) {
    if let Some(tx) = ORDENES.get() {
        datos(|d| {
            d.trabajando = true;
            d.mensaje.clear();
        });
        let _ = tx.send(o);
    }
}

pub fn iniciar() {
    let (tx, rx) = channel();
    if ORDENES.set(tx).is_ok() {
        std::thread::spawn(move || bucle(&rx));
    }
}

/// Batería y si está baja, para el icono.
pub fn resumen() -> (Carga, String) {
    datos(|d| match &d.estado {
        None => (Carga::SinMouse, "AtkR6 · mouse no conectado".into()),
        Some(e) => {
            let carga = match e.bateria {
                b if e.cargando => Carga::Cargando(b),
                b if b <= BAJA => Carga::Baja(b),
                b => Carga::Normal(b),
            };
            let extra = match d.minutos {
                _ if e.cargando => " · cargando".into(),
                Some(m) if m >= 60 => format!(" · quedan unas {} h de uso", m / 60),
                Some(m) => format!(" · quedan unos {m} min de uso"),
                None => String::new(),
            };
            (carga, format!("AtkR6 · {} %{extra}", e.bateria))
        }
    })
}

/// Tiempo desde la última vez que se usó el PC.
fn inactivo() -> Duration {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: la estructura lleva su tamaño.
    let ms = unsafe {
        GetLastInputInfo(&mut i);
        GetTickCount().wrapping_sub(i.dwTime)
    };
    Duration::from_millis(ms as u64)
}

const REPOSO: Duration = Duration::from_secs(60);
const REINTENTO: Duration = Duration::from_secs(3);

fn bucle(rx: &Receiver<Orden>) {
    let mut est = Estimador::de_json(&ajustes::leer("bateria"));
    let mut leido: Option<Instant> = None; // última respuesta del mouse
    let mut intento: Option<Instant> = None;
    loop {
        let orden = match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(o) => Some(o),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        actualizar::revisar_si_toca();
        if orden.is_none() {
            let pid = protocolo::conectado();
            let (antes, dormido) = datos(|d| (d.estado.as_ref().map(|e| e.pid), d.dormido));
            let desde = intento.map_or(Duration::MAX, |i| i.elapsed());
            let toca = match (antes, pid) {
                (a, p) if a.is_some() && a != p => true, // se desconectó o cambió de conexión
                (Some(_), _) if !dormido => desde >= REPOSO && inactivo() < REPOSO,
                // Dormido: solo tiene sentido insistir si alguien está usando el PC.
                (_, Some(_)) => desde >= REINTENTO && (inactivo() < REINTENTO || antes.is_none()),
                _ => desde >= REINTENTO,
            };
            if !toca {
                continue;
            }
        }
        intento = Some(Instant::now());
        let cambio = matches!(orden, Some(Orden::Cambiar(_)));
        let r = match &orden {
            Some(Orden::Cambiar(c)) => protocolo::aplicar(c),
            _ => protocolo::leer(),
        };
        datos(|d| {
            d.trabajando = false;
            d.cambios += cambio as u32;
            d.dormido = matches!(&r, Err(m) if m == protocolo::NO_RESPONDE);
            match r {
                Ok(e) => {
                    let uso = leido.map_or(0.0, |l| l.elapsed().min(REPOSO * 3 / 2).as_secs_f64());
                    leido = Some(Instant::now());
                    est.anotar(e.bateria, e.cargando, uso);
                    d.minutos = est.minutos(e.bateria).filter(|_| !e.cargando);
                    d.estado = Some(e);
                    if cambio {
                        (d.mensaje, d.fallo) = ("Guardado en el mouse".into(), false);
                    } else if d.fallo {
                        (d.mensaje, d.fallo) = (String::new(), false);
                    }
                }
                Err(m) => {
                    // Dormido no es desconectado: se conserva lo último que se leyó.
                    if !d.dormido && !cambio || protocolo::conectado() != d.estado.as_ref().map(|e| e.pid) {
                        d.estado = None;
                    }
                    if cambio || d.estado.is_none() {
                        (d.mensaje, d.fallo) = (m, true);
                    }
                }
            }
        });
        if !protocolo::SIMULADO.load(std::sync::atomic::Ordering::Relaxed) {
            let j = est.json();
            if ajustes::leer("bateria") != j {
                ajustes::guardar("bateria", j);
            }
        }
        bandeja::refrescar();
    }
}
