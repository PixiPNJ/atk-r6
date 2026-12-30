//! Cuenta las lecturas por segundo que llegan de verdad del mouse, con «Raw Input» de Windows.
use crate::{ancho, protocolo::SIMULADO};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};
use std::{mem, ptr, thread};
use windows_sys::Win32::Foundation::{HANDLE, HWND};
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const DURACION: Duration = Duration::from_secs(6);
/// Se toma el mejor medio segundo: el mouse solo envía lecturas mientras se mueve.
const TRAMO: Duration = Duration::from_millis(500);

static ACTIVO: AtomicBool = AtomicBool::new(false);
static MEDIDO: AtomicI32 = AtomicI32::new(-1);

/// (si está midiendo, lecturas por segundo; -1 = sin medir)
pub fn estado() -> (bool, i32) {
    (ACTIVO.load(Ordering::Relaxed), MEDIDO.load(Ordering::Relaxed))
}

pub fn olvidar() {
    if !ACTIVO.load(Ordering::Relaxed) {
        MEDIDO.store(-1, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Cuenta {
    tramo: VecDeque<Instant>,
    mejor: usize,
}

impl Cuenta {
    fn llega(&mut self, t: Instant) {
        self.tramo.push_back(t);
        while self.tramo.front().is_some_and(|p| t - *p >= TRAMO) {
            self.tramo.pop_front();
        }
        self.mejor = self.mejor.max(self.tramo.len());
    }

    fn por_segundo(&self) -> i32 {
        (self.mejor as f32 / TRAMO.as_secs_f32()).round() as i32
    }
}

/// Verdadero si la lectura viene del R6, y no de otro mouse o del panel táctil.
fn es_r6(d: HANDLE) -> bool {
    let mut n = 0u32;
    // SAFETY: la primera llamada da el tamaño y la segunda escribe como mucho eso.
    let nombre = unsafe {
        GetRawInputDeviceInfoW(d, RIDI_DEVICENAME, ptr::null_mut(), &mut n);
        let mut b = vec![0u16; n as usize];
        GetRawInputDeviceInfoW(d, RIDI_DEVICENAME, b.as_mut_ptr().cast(), &mut n);
        String::from_utf16_lossy(&b)
    };
    nombre.to_uppercase().contains("VID_373E")
}

fn registrar(ventana: HWND, opciones: u32) -> bool {
    let d = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: opciones, hwndTarget: ventana };
    // SAFETY: se pasa una sola estructura con su tamaño.
    unsafe { RegisterRawInputDevices(&d, 1, size_of::<RAWINPUTDEVICE>() as u32) != 0 }
}

pub fn medir() {
    if ACTIVO.swap(true, Ordering::Relaxed) {
        return;
    }
    MEDIDO.store(0, Ordering::Relaxed);
    thread::spawn(|| {
        // SAFETY: la ventana (oculta, solo para mensajes) vive y se destruye en este hilo.
        unsafe {
            let (clase, nulo) = (ancho("STATIC"), ptr::null_mut());
            let v = CreateWindowExW(0, clase.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, nulo, nulo, ptr::null());
            if !v.is_null() && registrar(v, RIDEV_INPUTSINK) {
                contar(v);
                registrar(ptr::null_mut(), RIDEV_REMOVE);
            }
            if !v.is_null() {
                DestroyWindow(v);
            }
        }
        ACTIVO.store(false, Ordering::Relaxed);
    });
}

/// # Safety
/// `v` debe ser una ventana de este hilo.
unsafe fn contar(v: HWND) {
    let (inicio, mut cuenta) = (Instant::now(), Cuenta::default());
    let (mut ultimo, todos) = ((ptr::null_mut(), false), SIMULADO.load(Ordering::Relaxed));
    // SAFETY: el temporizador garantiza que GetMessageW vuelva aunque el mouse no se mueva.
    unsafe {
        SetTimer(v, 1, 100, None);
        let mut m: MSG = mem::zeroed();
        while inicio.elapsed() < DURACION && GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 {
            if m.message == WM_INPUT {
                let mut r: RAWINPUT = mem::zeroed();
                let mut n = size_of::<RAWINPUT>() as u32;
                let cab = size_of::<RAWINPUTHEADER>() as u32;
                let leidos = GetRawInputData(m.lParam as HRAWINPUT, RID_INPUT, (&raw mut r).cast(), &mut n, cab);
                if leidos != u32::MAX && r.header.dwType == RIM_TYPEMOUSE {
                    if r.header.hDevice != ultimo.0 {
                        ultimo = (r.header.hDevice, es_r6(r.header.hDevice));
                    }
                    if ultimo.1 || todos {
                        cuenta.llega(Instant::now());
                        MEDIDO.store(cuenta.por_segundo(), Ordering::Relaxed);
                    }
                }
            }
            DispatchMessageW(&m);
        }
        KillTimer(v, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cuenta_el_mejor_tramo() {
        let (t, mut c) = (Instant::now(), Cuenta::default());
        // Un segundo lento (100 Hz) y luego uno a 1000 Hz
        for i in 0..100 {
            c.llega(t + Duration::from_millis(i * 10));
        }
        assert_eq!(c.por_segundo(), 100);
        for i in 0..1000 {
            c.llega(t + Duration::from_millis(1000 + i));
        }
        assert_eq!(c.por_segundo(), 1000);
    }
}
