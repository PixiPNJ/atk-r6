//! Configurador del ATTACK SHARK R6: ventana, web local y línea de comandos.
mod protocolo;
mod ventana;
mod web;

use protocolo::{Cambio, Estado, Res, SIMULADO, aplicar, conexion, leer};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::Ordering;

/// Imagen opcional del mouse que pone el usuario; sin ella se usa el dibujo.
fn foto() -> Option<Vec<u8>> {
    let datos = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
    std::fs::read(datos.join("atk-r6/mouse.png")).ok()
}

pub const REPO: &str = env!("CARGO_PKG_REPOSITORY");
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Abre un enlace en el navegador; dentro del Flatpak pasa por el portal.
fn abrir_enlace(url: &str) -> bool {
    match std::process::Command::new("xdg-open").arg(url).spawn() {
        Ok(mut hijo) => {
            std::thread::spawn(move || hijo.wait()); // para no dejar procesos zombis
            true
        }
        Err(_) => false,
    }
}

const AYUDA: &str = "\
Configura el ATTACK SHARK R6 (cable o receptor 2.4G).

  atk-r6                      abre la ventana
  atk-r6 web                  abre la interfaz en el navegador
  atk-r6 estado               muestra la configuración (solo lee)
  atk-r6 hz 1000              cambia el polling rate
  atk-r6 dpi 800 1600 3200    define los niveles de DPI (de 1 a 6)
  atk-r6 nivel 2              elige el nivel de DPI activo

  atk-r6 permiso              muestra el comando que da acceso al mouse

  --simulado                  usa un mouse de prueba en vez del real";

fn mostrar(e: &Estado) {
    println!("Conexión:  {}\nFirmware:  {}", conexion(e.pid), e.firmware);
    if e.pid == protocolo::RECEPTOR {
        println!("Receptor:  {}", e.receptor.as_deref().unwrap_or("no se pudo leer"));
    }
    if !e.firmware_coincide() {
        println!("Aviso: el firmware del mouse y el del receptor no coinciden.");
    }
    println!("Batería:   {}%{}", e.bateria, if e.cargando { " (cargando)" } else { "" });
    println!("Perfil:    {}", e.perfil);
    println!("Polling:   {}", e.hz.map_or("desconocido".into(), |h| format!("{h} Hz")));
    println!("DPI:");
    for (i, [x, y]) in e.niveles.iter().enumerate() {
        let valor = if x == y { x.to_string() } else { format!("{x} x {y}") };
        println!("  {} {}: {valor}", if i + 1 == e.activo { '>' } else { ' ' }, i + 1);
    }
}

fn numero<T: std::str::FromStr>(s: &str) -> Res<T> {
    s.parse().map_err(|_| format!("«{s}» no es un número válido"))
}

fn ejecutar(args: &[&str]) -> Res<()> {
    let e = match args {
        [] => return ventana::abrir(),
        ["web"] => return web::servir(true),
        ["web", "--no-abrir"] => return web::servir(false),
        ["estado"] => leer()?,
        ["hz", v] => aplicar(&Cambio::Hz(numero(v)?))?,
        ["nivel", v] => aplicar(&Cambio::Activo(numero(v)?))?,
        ["dpi", v @ ..] if !v.is_empty() => {
            let n: Res<Vec<_>> = v.iter().map(|x| numero(x).map(|d| [d, d])).collect();
            aplicar(&Cambio::Dpi(n?))?
        }
        ["permiso"] => {
            println!("{}", protocolo::orden_permiso());
            return Ok(());
        }
        ["--version" | "-V"] => {
            println!("atk-r6 {VERSION}");
            return Ok(());
        }
        ["-h" | "--help" | "ayuda"] => {
            println!("{AYUDA}");
            return Ok(());
        }
        _ => return Err(format!("orden no reconocida.\n\n{AYUDA}")),
    };
    mostrar(&e);
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    SIMULADO.store(args.iter().any(|a| a == "--simulado"), Ordering::Relaxed);
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--simulado").collect();
    if !matches!(args[..], [] | ["web", ..]) {
        // Que "atk-r6 estado | head" termine sin error. No sirve para la web: la cerraría.
        // SAFETY: se cambia antes de crear ningún hilo.
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    }
    match ejecutar(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            if e == protocolo::SIN_PERMISO {
                eprintln!("\n{}", protocolo::orden_permiso());
            }
            ExitCode::FAILURE
        }
    }
}
