//! Icono junto al reloj, y aviso a la app ya abierta si se vuelve a ejecutar.
use crate::{ancho, tiburon, trabajo};
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::{mem, ptr};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const NADA: i32 = 0;
pub const MOSTRAR: i32 = 1;
pub const SALIR: i32 = 2;

const CLASE: &str = "AtkR6Bandeja";
const M_ICONO: u32 = WM_APP + 1;
const M_REFRESCAR: u32 = WM_APP + 2;
const M_MOSTRAR: u32 = WM_APP + 3;
const M_SALIR: u32 = WM_APP + 4; // lo envía el instalador

static EVENTO: AtomicI32 = AtomicI32::new(NADA);
static VENTANA: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
static CREADA: AtomicI32 = AtomicI32::new(0); // mensaje «TaskbarCreated»

pub fn evento() -> i32 {
    EVENTO.swap(NADA, Ordering::Relaxed)
}

/// Falso si la app ya estaba abierta: en ese caso le pide que se muestre.
pub fn unica() -> bool {
    // SAFETY: el mutex se deja abierto a propósito hasta que termine el proceso.
    unsafe {
        CreateMutexW(ptr::null(), 0, ancho("Local\\AtkR6").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        let otra = FindWindowW(ancho(CLASE).as_ptr(), ptr::null());
        if !otra.is_null() {
            let mut pid = 0;
            GetWindowThreadProcessId(otra, &mut pid);
            AllowSetForegroundWindow(pid);
            PostMessageW(otra, M_MOSTRAR, 0, 0);
        }
        false
    }
}

pub fn refrescar() {
    let v = VENTANA.load(Ordering::Relaxed);
    if !v.is_null() {
        // SAFETY: si la ventana ya no existe, Windows devuelve un error y nada más.
        unsafe { PostMessageW(v, M_REFRESCAR, 0, 0) };
    }
}

pub fn quitar() {
    let v = VENTANA.swap(ptr::null_mut(), Ordering::Relaxed);
    if !v.is_null() {
        // SAFETY: la estructura identifica el icono creado por `poner`.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &datos(v)) };
    }
}

fn datos(v: HWND) -> NOTIFYICONDATAW {
    // SAFETY: todo ceros es un valor válido.
    let mut d: NOTIFYICONDATAW = unsafe { mem::zeroed() };
    (d.cbSize, d.hWnd, d.uID) = (size_of::<NOTIFYICONDATAW>() as u32, v, 1);
    d
}

fn poner(v: HWND, accion: u32) {
    let (bateria, texto) = trabajo::resumen();
    let mut d = datos(v);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = M_ICONO;
    for (a, b) in d.szTip.iter_mut().zip(texto.encode_utf16().take(127)) {
        *a = b;
    }
    // SAFETY: el búfer tiene n×n píxeles de 32 bits; el shell copia el icono, así que se libera.
    unsafe {
        let n = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let (color, mascara) = (tiburon::icono(n as usize, bateria), vec![0u8; (n * n) as usize]);
        d.hIcon = CreateIcon(ptr::null_mut(), n, n, 1, 32, mascara.as_ptr(), color.as_ptr());
        if Shell_NotifyIconW(accion, &d) == 0 && accion == NIM_MODIFY {
            Shell_NotifyIconW(NIM_ADD, &d);
        }
        DestroyIcon(d.hIcon);
    }
}

fn menu(v: HWND) {
    // SAFETY: el menú se crea y se destruye aquí, en el hilo de la ventana.
    unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING, MOSTRAR as usize, ancho("Abrir AtkR6").as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, ptr::null());
        AppendMenuW(m, MF_STRING, SALIR as usize, ancho("Salir").as_ptr());
        SetMenuDefaultItem(m, MOSTRAR as u32, 0);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        SetForegroundWindow(v); // sin esto el menú no se cierra al pulsar fuera
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, 0, v, ptr::null());
        DestroyMenu(m);
        if r != 0 {
            EVENTO.store(r, Ordering::Relaxed);
        }
    }
}

unsafe extern "system" fn proceso(v: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        M_ICONO if l as u32 == WM_LBUTTONUP => EVENTO.store(MOSTRAR, Ordering::Relaxed),
        M_ICONO if l as u32 == WM_RBUTTONUP => menu(v),
        M_MOSTRAR => EVENTO.store(MOSTRAR, Ordering::Relaxed),
        M_SALIR => EVENTO.store(SALIR, Ordering::Relaxed),
        M_REFRESCAR => poner(v, NIM_MODIFY),
        // Windows cierra la sesión: que la app termine en orden.
        WM_ENDSESSION if w != 0 => quitar(),
        // El Explorador se reinició y perdió los iconos.
        _ if m != 0 && m as i32 == CREADA.load(Ordering::Relaxed) => poner(v, NIM_ADD),
        // SAFETY: se reenvían los mismos argumentos recibidos.
        _ => return unsafe { DefWindowProcW(v, m, w, l) },
    }
    0
}

pub fn iniciar() {
    std::thread::spawn(|| {
        // SAFETY: la ventana y su bucle de mensajes viven en este hilo.
        unsafe {
            CREADA.store(RegisterWindowMessageW(ancho("TaskbarCreated").as_ptr()) as i32, Ordering::Relaxed);
            let clase = ancho(CLASE);
            let mut c: WNDCLASSW = mem::zeroed();
            c.lpfnWndProc = Some(proceso);
            c.hInstance = GetModuleHandleW(ptr::null());
            c.lpszClassName = clase.as_ptr();
            RegisterClassW(&c);
            let nulo = ptr::null_mut();
            let v = CreateWindowExW(0, clase.as_ptr(), clase.as_ptr(), 0, 0, 0, 0, 0, nulo, nulo, c.hInstance, ptr::null());
            if v.is_null() {
                return;
            }
            VENTANA.store(v, Ordering::Relaxed);
            poner(v, NIM_ADD);
            let mut m = mem::zeroed();
            while GetMessageW(&mut m, nulo, 0, 0) > 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    });
}
