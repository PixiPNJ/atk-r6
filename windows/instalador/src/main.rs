//! Instala AtkR6 para el usuario actual, sin permisos de administrador.
//!
//!   AtkR6-windows-x86_64.exe                   instala (pregunta antes) y abre la app
//!   AtkR6-windows-x86_64.exe /actualizar PID   espera a que se cierre la app, la reemplaza y la abre
//!   Desinstalar.exe /desinstalar               la quita (lo usa «Aplicaciones instaladas»)
#![windows_subsystem = "windows"]

use std::ffi::{OsStr, c_void};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{env, fs, io, ptr, thread};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::GUID;

const APP: &[u8] = include_bytes!("../../interfaz/AtkR6.exe");
const NUCLEO: &[u8] = include_bytes!("../../interfaz/lib/atk_r6_nucleo.dll");
const VERSION: &str = env!("CARGO_PKG_VERSION");
const REPO: &str = "https://github.com/PixiPNJ/atk-r6";
const DESINSTALAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\AtkR6";
const ARRANQUE: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

type Res<T> = Result<T, String>;

fn ancho(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

fn aviso(texto: &str, tipo: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    // SAFETY: las cadenas terminan en cero.
    unsafe { MessageBoxW(ptr::null_mut(), ancho(texto).as_ptr(), ancho("AtkR6").as_ptr(), tipo) }
}

fn variable(n: &str) -> Res<PathBuf> {
    env::var_os(n).map(PathBuf::from).ok_or_else(|| format!("Falta la variable {n}."))
}

fn carpeta() -> Res<PathBuf> {
    Ok(variable("LOCALAPPDATA")?.join(r"Programs\AtkR6"))
}

fn acceso_directo() -> Res<PathBuf> {
    Ok(variable("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\AtkR6.lnk"))
}

/// Reemplaza un archivo. Reintenta un momento por si la app aún se está cerrando.
fn escribir(ruta: &Path, datos: &[u8]) -> Res<()> {
    let nuevo = ruta.with_extension("nuevo");
    let mut r: io::Result<()> = Ok(());
    for _ in 0..20 {
        r = fs::write(&nuevo, datos).and_then(|()| fs::rename(&nuevo, ruta));
        if r.is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(250));
    }
    let _ = fs::remove_file(&nuevo);
    Err(format!("No pude escribir {}: {}", ruta.display(), r.unwrap_err()))
}

fn registrar(nombre: &str, tipo: REG_VALUE_TYPE, datos: &[u8]) -> Res<()> {
    let (clave, nombre) = (ancho(DESINSTALAR), ancho(nombre));
    // SAFETY: las cadenas terminan en cero y se indica el tamaño de los datos.
    let r = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr(), tipo, datos.as_ptr().cast(), datos.len() as u32)
    };
    if r == 0 { Ok(()) } else { Err(format!("No pude escribir en el registro (error {r}).")) }
}

fn registrar_texto(nombre: &str, texto: impl AsRef<OsStr>) -> Res<()> {
    let b: Vec<u8> = ancho(texto).iter().flat_map(|c| c.to_le_bytes()).collect();
    registrar(nombre, REG_SZ, &b)
}

fn instalar() -> Res<PathBuf> {
    let dir = carpeta()?;
    fs::create_dir_all(&dir).map_err(|e| format!("No pude crear {}: {e}", dir.display()))?;
    let (app, quitar) = (dir.join("AtkR6.exe"), dir.join("Desinstalar.exe"));
    escribir(&dir.join("atk_r6_nucleo.dll"), NUCLEO)?;
    escribir(&app, APP)?;
    let yo = env::current_exe().and_then(fs::read).map_err(|e| format!("No pude copiar el desinstalador: {e}"))?;
    escribir(&quitar, &yo)?;
    crear_acceso(&app, &acceso_directo()?)?;

    registrar_texto("DisplayName", "AtkR6")?;
    registrar_texto("DisplayVersion", VERSION)?;
    registrar_texto("DisplayIcon", &app)?;
    registrar_texto("Publisher", "PixiPNJ")?;
    registrar_texto("InstallLocation", &dir)?;
    registrar_texto("URLInfoAbout", REPO)?;
    registrar_texto("UninstallString", format!("\"{}\" /desinstalar", quitar.display()))?;
    let kb = ((APP.len() + NUCLEO.len() + yo.len()) / 1024) as u32;
    for (n, v) in [("EstimatedSize", kb), ("NoModify", 1), ("NoRepair", 1)] {
        registrar(n, REG_DWORD, &v.to_le_bytes())?;
    }
    Ok(app)
}

/// Acceso directo del menú Inicio, con la interfaz COM IShellLinkW.
#[allow(clippy::missing_transmute_annotations)] // cada tipo se indica en el destino
fn crear_acceso(app: &Path, lnk: &Path) -> Res<()> {
    type Met<A> = unsafe extern "system" fn(*mut c_void, A) -> i32;
    const LINK: GUID = GUID::from_u128(0x00021401_0000_0000_c000_000000000046);
    const ISHELLLINKW: GUID = GUID::from_u128(0x000214f9_0000_0000_c000_000000000046);
    const IPERSISTFILE: GUID = GUID::from_u128(0x0000010b_0000_0000_c000_000000000046);
    let (app_w, dir_w, lnk_w) = (ancho(app), ancho(app.parent().unwrap_or(app)), ancho(lnk));
    // SAFETY: los índices son los de las tablas publicadas de IUnknown, IShellLinkW e IPersistFile.
    let r = unsafe {
        let metodo = |o: *mut c_void, i: usize| *(*o.cast::<*const *const c_void>()).add(i);
        CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
        let mut o = ptr::null_mut();
        let mut r = CoCreateInstance(&LINK, ptr::null_mut(), CLSCTX_INPROC_SERVER, &ISHELLLINKW, &mut o);
        if r >= 0 {
            let soltar = |o: *mut c_void| {
                std::mem::transmute::<_, unsafe extern "system" fn(*mut c_void) -> u32>(metodo(o, 2))(o)
            };
            std::mem::transmute::<_, Met<*const u16>>(metodo(o, 20))(o, app_w.as_ptr()); // SetPath
            std::mem::transmute::<_, Met<*const u16>>(metodo(o, 9))(o, dir_w.as_ptr()); // SetWorkingDirectory
            let mut f = ptr::null_mut();
            type Consulta = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
            r = std::mem::transmute::<_, Consulta>(metodo(o, 0))(o, &IPERSISTFILE, &mut f);
            if r >= 0 {
                type Guardar = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;
                r = std::mem::transmute::<_, Guardar>(metodo(f, 6))(f, lnk_w.as_ptr(), 1); // Save
                soltar(f);
            }
            soltar(o);
        }
        r
    };
    if r >= 0 { Ok(()) } else { Err(format!("No pude crear el acceso directo (error {r:#x}).")) }
}

/// Pide a la app abierta que se cierre y espera. El menú de la bandeja usa el mismo mensaje.
fn cerrar_app() {
    // SAFETY: si la ventana desaparece entre medias, las llamadas fallan sin más.
    unsafe {
        let v = FindWindowW(ancho("AtkR6Bandeja").as_ptr(), ptr::null());
        if !v.is_null() {
            let mut pid = 0;
            GetWindowThreadProcessId(v, &mut pid);
            PostMessageW(v, WM_APP + 4, 0, 0);
            esperar(pid);
        }
    }
}

fn esperar(pid: u32) -> bool {
    // SAFETY: el proceso solo se abre para esperar a que termine.
    unsafe {
        let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if p.is_null() {
            return true; // ya terminó
        }
        let r = WaitForSingleObject(p, 15_000);
        CloseHandle(p);
        r == WAIT_OBJECT_0
    }
}

fn desinstalar() -> Res<()> {
    cerrar_app();
    let dir = carpeta()?;
    // Solo lo que puso este instalador; los ajustes del usuario se conservan.
    let _ = fs::remove_file(acceso_directo()?);
    for f in ["AtkR6.exe", "atk_r6_nucleo.dll"] {
        match fs::remove_file(dir.join(f)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(format!("No pude borrar {f}: {e}")),
            _ => {}
        }
    }
    // SAFETY: las cadenas terminan en cero.
    unsafe {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, ancho(ARRANQUE).as_ptr(), ancho("AtkR6").as_ptr());
        RegDeleteTreeW(HKEY_CURRENT_USER, ancho(DESINSTALAR).as_ptr());
    }
    aviso("AtkR6 se desinstaló.", MB_OK | MB_ICONINFORMATION);
    // Un programa no puede borrarse a sí mismo: lo hace cmd al terminar este.
    let orden = format!(
        "/d /c ping -n 3 127.0.0.1 >nul & del \"{0}\\Desinstalar.exe\" & rmdir \"{0}\"",
        dir.display()
    );
    use std::os::windows::process::CommandExt;
    let _ = Command::new("cmd.exe").raw_arg(orden).creation_flags(0x0800_0000).current_dir(env::temp_dir()).spawn();
    Ok(())
}

fn ejecutar(args: &[String]) -> Res<()> {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["/desinstalar"] => {
            if aviso("¿Desinstalar AtkR6?", MB_YESNO | MB_ICONQUESTION) == IDYES {
                desinstalar()?;
            }
            Ok(())
        }
        ["/actualizar", pid] => {
            if !esperar(pid.parse().map_err(|_| "Proceso no válido.")?) {
                return Err("AtkR6 sigue abierto. Ciérralo e inténtalo de nuevo.".into());
            }
            abrir(&instalar()?)
        }
        ["/silencioso"] => {
            cerrar_app();
            instalar().map(|_| ())
        }
        [] => {
            let p = format!("¿Instalar AtkR6 {VERSION}?\n\nSe instala solo para tu usuario, sin permisos de administrador.");
            if aviso(&p, MB_YESNO | MB_ICONQUESTION) != IDYES {
                return Ok(());
            }
            cerrar_app();
            abrir(&instalar()?)
        }
        _ => Err("Opción no reconocida.".into()),
    }
}

fn abrir(app: &Path) -> Res<()> {
    Command::new(app).spawn().map(|_| ()).map_err(|e| format!("Se instaló, pero no pude abrir la app: {e}"))
}

fn main() {
    if let Err(e) = ejecutar(&env::args().skip(1).collect::<Vec<_>>()) {
        aviso(&e, MB_OK | MB_ICONERROR);
        std::process::exit(1);
    }
}
