//! Interfaz web local: solo escucha en 127.0.0.1 y exige un enlace secreto.
use crate::protocolo::{self, Cambio, Nivel, Res};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use std::{process, thread};

const HTML: &str = include_str!("web.html");
const ICONO: &[u8] = include_bytes!("../datos/io.github.PixiPNJ.AtkR6.svg");
const INACTIVA: u64 = 180; // se cierra sola tras cerrar la pestaña

fn segundos() -> u64 {
    static INICIO: OnceLock<Instant> = OnceLock::new();
    INICIO.get_or_init(Instant::now).elapsed().as_secs()
}

fn token() -> Res<String> {
    let mut b = [0u8; 24];
    File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| e.to_string())?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn igual(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |s, (x, y)| s | (x ^ y)) == 0
}

pub fn servir(abrir: bool) -> Res<()> {
    let token = Arc::new(token()?);
    let srv = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let puerto = srv.local_addr().map_err(|e| e.to_string())?.port();
    let url = format!("http://127.0.0.1:{puerto}/?t={token}");
    println!("Interfaz abierta en {url}\nCtrl+C para salir.");
    if abrir && !crate::abrir_enlace(&url) {
        println!("No pude abrir el navegador; copia el enlace.");
    }
    let visto = Arc::new(AtomicU64::new(segundos()));
    let v = visto.clone();
    thread::spawn(move || {
        while segundos().saturating_sub(v.load(Ordering::Relaxed)) < INACTIVA {
            thread::sleep(Duration::from_secs(5));
        }
        process::exit(0);
    });
    for s in srv.incoming().flatten() {
        let (token, visto) = (token.clone(), visto.clone());
        thread::spawn(move || atender(s, &token, &visto));
    }
    Ok(())
}

fn pagina(token: &str) -> String {
    HTML.replace("__TOKEN__", token)
        .replace("__VERSION__", crate::VERSION)
        .replace("__REPO__", crate::REPO)
}

fn atender(s: TcpStream, token: &str, visto: &AtomicU64) -> Option<()> {
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut ent = BufReader::new(s.try_clone().ok()?.take(16384));
    let mut linea = String::new();
    ent.read_line(&mut linea).ok()?;
    let mut partes = linea.split_whitespace();
    let (metodo, ruta) = (partes.next()?.to_owned(), partes.next()?.to_owned());
    let (mut largo, mut clave) = (0usize, String::new());
    loop {
        let mut l = String::new();
        if ent.read_line(&mut l).ok()? == 0 || l.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = l.split_once(':') {
            match k.to_ascii_lowercase().as_str() {
                "content-length" => largo = v.trim().parse().ok()?,
                "x-token" => clave = v.trim().into(),
                _ => {}
            }
        }
    }
    if metodo == "GET" {
        if igual(&ruta, &format!("/icono.svg?t={token}")) {
            return responder(s, "200 OK", "image/svg+xml", ICONO);
        }
        if igual(&ruta, &format!("/mouse.png?t={token}")) {
            return match crate::foto() {
                Some(f) => responder(s, "200 OK", "image/png", &f),
                None => responder(s, "404 Not Found", "text/plain", b""),
            };
        }
        return if igual(&ruta, &format!("/?t={token}")) {
            responder(s, "200 OK", "text/html; charset=utf-8", pagina(token).as_bytes())
        } else {
            responder(s, "403 Forbidden", "text/plain; charset=utf-8", "Abre la app desde el menú.".as_bytes())
        };
    }
    if metodo != "POST" || largo > 4096 || !igual(&clave, token) {
        return responder(s, "403 Forbidden", "application/json", br#"{"error":"No autorizado"}"#);
    }
    let mut cuerpo = vec![0; largo];
    ent.read_exact(&mut cuerpo).ok()?;
    visto.store(segundos(), Ordering::Relaxed);
    let datos = serde_json::from_slice(&cuerpo).unwrap_or(Value::Null);
    let r = accion(ruta.strip_prefix("/api/").unwrap_or(""), &datos)
        .unwrap_or_else(|e| {
        let orden = (e == protocolo::SIN_PERMISO).then(protocolo::orden_permiso);
        json!({"error": e, "orden": orden})
    });
    responder(s, "200 OK", "application/json", r.to_string().as_bytes())
}

fn accion(nombre: &str, d: &Value) -> Res<Value> {
    let numero = |k: &str| d[k].as_u64().and_then(|n| u32::try_from(n).ok()).ok_or("Datos no válidos");
    let cambio = match nombre {
        "ping" => return Ok(json!({"conexion": protocolo::conectado().map(protocolo::conexion)})),
        "estado" => return protocolo::leer().map(|e| e.json()),
        "hz" => Cambio::Hz(numero("hz")?),
        "activo" => Cambio::Activo(numero("nivel")? as usize),
        "dpi" => Cambio::Dpi(
            serde_json::from_value::<Vec<Nivel>>(d["niveles"].clone()).map_err(|_| "DPI no válido")?,
        ),
        _ => return Err("No existe".into()),
    };
    protocolo::aplicar(&cambio).map(|e| e.json())
}

fn responder(mut s: TcpStream, codigo: &str, tipo: &str, cuerpo: &[u8]) -> Option<()> {
    write!(
        s,
        "HTTP/1.1 {codigo}\r\nContent-Type: {tipo}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         Connection: close\r\n\r\n",
        cuerpo.len()
    )
    .and_then(|()| s.write_all(cuerpo))
    .ok()
}
