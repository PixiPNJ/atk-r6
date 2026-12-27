//! Comunicación con el mouse. Ver PROTOCOLO.md.
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::Duration;

const VENDOR: u32 = 0x373E;
pub const CABLE: u32 = 0x0021;
pub const RECEPTOR: u32 = 0x0022;
const HZ: [(u32, u8); 7] =
    [(125, 8), (250, 4), (500, 2), (1000, 1), (2000, 32), (4000, 64), (8000, 128)];
pub const DPI_MIN: u16 = 50;
pub const DPI_MAX: u16 = 42000;
pub const DPI_PASO: u16 = 50;
pub const MAX_NIVELES: usize = 6;

const TAM: usize = 65; // report ID (0) + 64 bytes
const OK: u8 = 0xA1;

type Buf = [u8; TAM];
pub type Res<T> = Result<T, String>;
pub type Nivel = [u16; 2]; // X, Y

/// Con `--simulado` se usa un mouse de mentira, para probar sin hardware.
pub static SIMULADO: AtomicBool = AtomicBool::new(false);

pub const SIN_PERMISO: &str = "Falta el permiso para acceder al mouse. Ejecuta el comando en una \
    terminal (pide tu contraseña) y vuelve a conectar el mouse.";

/// Comando que instala la regla udev. Un Flatpak no puede hacerlo por sí mismo.
pub fn orden_permiso() -> String {
    let regla = include_str!("../datos/60-atk-r6.rules").lines().last().unwrap_or_default();
    format!(
        "echo '{regla}' | sudo tee /etc/udev/rules.d/60-atk-r6.rules && \
         sudo udevadm control --reload && \
         sudo udevadm trigger --subsystem-match=hidraw --action=add"
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estado {
    pub pid: u32,
    pub firmware: String,
    pub receptor: Option<String>,
    pub cargando: bool,
    pub bateria: u8,
    pub perfil: u8,
    pub hz: Option<u32>,
    pub niveles: Vec<Nivel>,
    pub activo: usize,
}

pub fn conexion(pid: u32) -> &'static str {
    if pid == CABLE { "Cable USB" } else { "Inalámbrico 2.4G" }
}

pub fn hz_validos(pid: u32) -> Vec<u32> {
    let n = if pid == CABLE { 4 } else { HZ.len() };
    HZ[..n].iter().map(|x| x.0).collect()
}

impl Estado {
    /// Como el programa oficial: compara los tres primeros números.
    pub fn firmware_coincide(&self) -> bool {
        self.receptor.as_ref().is_none_or(|r| r[..8] == self.firmware[..8])
    }

    pub fn json(&self) -> Value {
        json!({"conexion": conexion(self.pid), "firmware": self.firmware,
            "firmware_receptor": self.receptor, "firmware_coincide": self.firmware_coincide(),
            "bateria": {"cargando": self.cargando, "porcentaje": self.bateria},
            "perfil": self.perfil, "hz": self.hz, "hz_validos": hz_validos(self.pid),
            "niveles": self.niveles, "activo": self.activo})
    }
}

// --- acceso al dispositivo ---

trait Canal {
    fn enviar(&mut self, b: &Buf) -> io::Result<()>;
    fn recibir(&mut self) -> io::Result<Buf>;
}

struct Hidraw(File);

impl Hidraw {
    fn ioctl(&self, nr: u64, b: &mut Buf) -> io::Result<()> {
        // _IOC(READ|WRITE, 'H', nr, 65): HIDIOCSFEATURE / HIDIOCGFEATURE
        let req = (3u64 << 30) | ((TAM as u64) << 16) | ((b'H' as u64) << 8) | nr;
        // SAFETY: `b` tiene los TAM bytes que declara la petición.
        let r = unsafe { libc::ioctl(self.0.as_raw_fd(), req as _, b.as_mut_ptr()) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

impl Canal for Hidraw {
    fn enviar(&mut self, b: &Buf) -> io::Result<()> {
        self.ioctl(0x06, &mut b.clone())
    }
    fn recibir(&mut self) -> io::Result<Buf> {
        let mut b = [0; TAM];
        self.ioctl(0x07, &mut b)?;
        Ok(b)
    }
}

/// Bytes del feature report sin número de un descriptor HID (0 si no hay).
fn feature_sin_id(d: &[u8]) -> u32 {
    let (mut i, mut bits, mut size, mut count) = (0, 0u32, 0u32, 0u32);
    while i < d.len() {
        let n = [0, 1, 2, 4][(d[i] & 3) as usize];
        let val = d.iter().skip(i + 1).take(n).rev().fold(0u32, |a, &b| a << 8 | b as u32);
        match d[i] & 0xFC {
            0x84 => return 0, // usa report IDs: no es la interfaz de configuración
            0x74 => size = val,
            0x94 => count = val,
            0xB0 => bits = bits.saturating_add(size.saturating_mul(count)),
            _ => {}
        }
        i += 1 + n;
    }
    bits / 8
}

/// Si están el cable y el receptor, gana el cable.
fn buscar() -> Res<(u32, String)> {
    let mut hallados = vec![];
    for nodo in fs::read_dir("/sys/class/hidraw").into_iter().flatten().flatten() {
        let dev = nodo.path().join("device");
        let Ok(uevent) = fs::read_to_string(dev.join("uevent")) else { continue };
        let Some(id) = uevent.lines().find_map(|l| l.strip_prefix("HID_ID=")) else { continue };
        let ids: Vec<u32> =
            id.split(':').filter_map(|x| u32::from_str_radix(x, 16).ok()).collect();
        let [_, VENDOR, pid @ (CABLE | RECEPTOR)] = ids[..] else { continue };
        if fs::read(dev.join("report_descriptor")).is_ok_and(|d| feature_sin_id(&d) == 64) {
            hallados.push((pid, format!("/dev/{}", nodo.file_name().to_string_lossy())));
        }
    }
    hallados.into_iter().min().ok_or_else(|| {
        "No encuentro el R6. Conéctalo por cable o con el receptor 2.4G \
         (por Bluetooth no se puede configurar)."
            .into()
    })
}

struct Mouse {
    canal: Box<dyn Canal>,
    pid: u32,
}

impl Mouse {
    fn abrir() -> Res<Self> {
        if SIMULADO.load(Ordering::Relaxed) {
            return Ok(Mouse { canal: Box::new(Falso([0; TAM])), pid: RECEPTOR });
        }
        let (pid, ruta) = buscar()?;
        let f = OpenOptions::new().read(true).write(true).open(&ruta).map_err(|e| {
            if e.kind() == io::ErrorKind::PermissionDenied {
                SIN_PERMISO.into()
            } else {
                format!("No pude abrir {ruta}: {e}")
            }
        })?;
        Ok(Mouse { canal: Box::new(Hidraw(f)), pid })
    }

    /// Envía una orden y espera su respuesta, con reintentos.
    /// `destino`: 2 = mouse, 0 = receptor.
    fn pedir(&mut self, destino: u8, clase: u8, cmd: u8, largo: usize, datos: &[u8]) -> Res<Buf> {
        let mut orden = [0; TAM];
        orden[3..7].copy_from_slice(&[destino, largo as u8, clase, cmd]);
        orden[7..7 + datos.len()].copy_from_slice(datos);
        let fallo = |e: io::Error| format!("Falló la comunicación con el mouse: {e}");
        for _ in 0..5 {
            self.canal.enviar(&orden).map_err(fallo)?;
            for _ in 0..4 {
                sleep(Duration::from_millis(30));
                let r = self.canal.recibir().map_err(fallo)?;
                if r[1] == OK && r[5] == clase && r[6] == cmd {
                    return Ok(r);
                }
                if r[1] > OK {
                    break; // ocupado o rechazado: reenviar
                }
            }
        }
        Err("El mouse no responde. Si está en inalámbrico, muévelo para despertarlo y reintenta.".into())
    }

    fn perfil(&mut self) -> Res<u8> {
        Ok(self.pedir(2, 0, 0x85, 1, &[])?[7])
    }

    fn version(&mut self, destino: u8) -> Res<String> {
        let r = self.pedir(destino, 0, 0x81, 16, &[])?;
        Ok(format!("{:02}.{:02}.{:02}.{:02}", r[7], r[8], r[9], r[10]))
    }

    fn niveles(&mut self, perfil: u8) -> Res<Vec<Nivel>> {
        let r = self.pedir(2, 1, 0x81, 10, &[perfil, MAX_NIVELES as u8])?;
        let n = (r[8] as usize).min(MAX_NIVELES);
        Ok(r[9..9 + 4 * n]
            .chunks(4)
            .map(|c| [u16::from_be_bytes([c[0], c[1]]), u16::from_be_bytes([c[2], c[3]])])
            .collect())
    }

    fn activo(&mut self, perfil: u8) -> Res<usize> {
        Ok(self.pedir(2, 1, 0x82, 2, &[perfil])?[8] as usize)
    }

    fn estado(&mut self) -> Res<Estado> {
        let perfil = self.perfil()?;
        let firmware = self.version(2)?;
        let bat = self.pedir(2, 0, 0x83, 2, &[])?;
        // Usa el mismo comando que `firmware`: pedirlo después de la batería evita tomar por
        // buena la respuesta anterior del mouse, que aún podría estar en el búfer.
        let receptor = if self.pid == RECEPTOR { self.version(0).ok() } else { None };
        let cod = match self.pedir(2, 1, 0x80, 2, &[perfil])?[8] {
            16 => 1,
            c => c,
        };
        Ok(Estado {
            pid: self.pid,
            firmware,
            receptor,
            cargando: bat[7] == 1,
            bateria: bat[8],
            perfil,
            hz: HZ.iter().find(|x| x.1 == cod).map(|x| x.0),
            niveles: self.niveles(perfil)?,
            activo: self.activo(perfil)?,
        })
    }

    fn poner(&mut self, c: &Cambio) -> Res<()> {
        match c {
            Cambio::Hz(hz) => {
                let validos = hz_validos(self.pid);
                let cod = HZ.iter().find(|x| x.0 == *hz && validos.contains(hz)).ok_or_else(|| {
                    format!("{hz} Hz no es válido por {}. Opciones: {validos:?}", conexion(self.pid))
                })?;
                let p = self.perfil()?;
                self.pedir(2, 1, 0x00, 2, &[p, cod.1])?;
            }
            Cambio::Dpi(niveles) => {
                validar(niveles)?;
                let p = self.perfil()?;
                let antes = self.niveles(p)?;
                let activo = self.activo(p)?;
                let mut datos = vec![p, niveles.len() as u8];
                datos.extend(niveles.iter().flatten().flat_map(|v| v.to_be_bytes()));
                self.pedir(2, 1, 0x01, datos.len(), &datos)?;
                let nuevo = seguir_activo(&antes, activo, niveles);
                if nuevo != activo {
                    self.pedir(2, 1, 0x02, 2, &[p, nuevo as u8])?;
                }
            }
            Cambio::Activo(n) => {
                let p = self.perfil()?;
                let total = self.niveles(p)?.len();
                if !(1..=total).contains(n) {
                    return Err(format!("El nivel debe estar entre 1 y {total}."));
                }
                self.pedir(2, 1, 0x02, 2, &[p, *n as u8])?;
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum Cambio {
    Hz(u32),
    Dpi(Vec<Nivel>),
    Activo(usize),
}

/// Nivel que debe quedar activo tras cambiar la lista: el mismo DPI, aunque cambie de posición.
fn seguir_activo(antes: &[Nivel], activo: usize, nuevos: &[Nivel]) -> usize {
    let i = activo.wrapping_sub(1);
    match antes.get(i) {
        Some(dpi) if nuevos.get(i) != Some(dpi) => {
            nuevos.iter().position(|n| n == dpi).map(|k| k + 1)
        }
        _ => None,
    }
    .unwrap_or(if (1..=nuevos.len()).contains(&activo) { activo } else { 1 })
}

fn validar(niveles: &[Nivel]) -> Res<()> {
    if !(1..=MAX_NIVELES).contains(&niveles.len()) {
        return Err(format!("Debe haber entre 1 y {MAX_NIVELES} niveles de DPI."));
    }
    match niveles.iter().flatten().find(|&&v| !(DPI_MIN..=DPI_MAX).contains(&v) || v % DPI_PASO != 0) {
        Some(v) => Err(format!(
            "DPI no válido: {v}. Usa múltiplos de {DPI_PASO} entre {DPI_MIN} y {DPI_MAX}."
        )),
        None => Ok(()),
    }
}

static TURNO: Mutex<()> = Mutex::new(());

/// Conexión presente ahora mismo. Solo mira /sys: no habla con el mouse ni lo despierta.
pub fn conectado() -> Option<u32> {
    if SIMULADO.load(Ordering::Relaxed) { Some(RECEPTOR) } else { buscar().ok().map(|x| x.0) }
}

pub fn leer() -> Res<Estado> {
    let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
    Mouse::abrir()?.estado()
}

/// Aplica un cambio, relee el mouse y confirma que quedó guardado.
pub fn aplicar(c: &Cambio) -> Res<Estado> {
    let _turno = TURNO.lock().unwrap_or_else(|e| e.into_inner());
    Mouse::abrir()?.poner(c)?;
    let mut r = Mouse::abrir().and_then(|mut m| m.estado());
    for _ in 0..3 {
        if r.is_ok() {
            break;
        }
        sleep(Duration::from_millis(700)); // puede reconectarse tras un cambio
        r = Mouse::abrir().and_then(|mut m| m.estado());
    }
    let e = r?;
    let guardado = match c {
        Cambio::Hz(h) => e.hz == Some(*h),
        Cambio::Dpi(n) => e.niveles == *n,
        Cambio::Activo(n) => e.activo == *n,
    };
    if guardado { Ok(e) } else { Err("El mouse recibió la orden pero no guardó el cambio.".into()) }
}

// --- mouse simulado ---

struct Memoria {
    hz: u8,
    activo: u8,
    niveles: Vec<u8>,
}

static MEMORIA: Mutex<Option<Memoria>> = Mutex::new(None);

struct Falso(Buf);

impl Canal for Falso {
    fn enviar(&mut self, b: &Buf) -> io::Result<()> {
        let mut g = MEMORIA.lock().unwrap();
        let m = g.get_or_insert_with(|| Memoria {
            hz: 1,
            activo: 1,
            niveles: [1600u16, 800, 3200, 5600, 8000, 42000]
                .iter()
                .flat_map(|v| [v.to_be_bytes(), v.to_be_bytes()].concat())
                .collect(),
        });
        let mut r = *b;
        r[1] = OK;
        match (b[5], b[6]) {
            (0, 0x81) => r[7..11].copy_from_slice(&[0, 0, 3, 1]),
            (0, 0x83) => r[7..9].copy_from_slice(&[0, 86]),
            (0, 0x85) => r[7] = 1,
            (1, 0x80) => r[8] = m.hz,
            (1, 0x00) => m.hz = b[8],
            (1, 0x82) => r[8] = m.activo,
            (1, 0x02) => m.activo = b[8],
            (1, 0x81) => {
                r[8] = (m.niveles.len() / 4) as u8;
                r[9..9 + m.niveles.len()].copy_from_slice(&m.niveles);
            }
            (1, 0x01) => {
                assert_eq!(b[4], b[8] * 4 + 2);
                m.niveles = b[9..9 + 4 * b[8] as usize].to_vec();
            }
            k => panic!("orden desconocida {k:?}"),
        }
        self.0 = r;
        Ok(())
    }
    fn recibir(&mut self) -> io::Result<Buf> {
        Ok(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cambios_y_validacion() {
        SIMULADO.store(true, Ordering::Relaxed);
        let e = leer().unwrap();
        assert_eq!((e.hz, e.activo, e.niveles.len()), (Some(1000), 1, 6));
        assert!(e.firmware_coincide());
        for h in hz_validos(RECEPTOR) {
            assert_eq!(aplicar(&Cambio::Hz(h)).unwrap().hz, Some(h));
        }
        aplicar(&Cambio::Activo(6)).unwrap();
        let e = aplicar(&Cambio::Dpi(vec![[50, 50], [42000, 42000]])).unwrap();
        assert_eq!((e.activo, e.niveles), (2, vec![[50, 50], [42000, 42000]]));
        let antes = leer().unwrap();
        for malo in [
            Cambio::Hz(999),
            Cambio::Dpi(vec![]),
            Cambio::Dpi(vec![[825, 825]]),
            Cambio::Dpi(vec![[42050, 800]]),
            Cambio::Activo(3),
            Cambio::Activo(0),
        ] {
            assert!(aplicar(&malo).is_err(), "{malo:?}");
        }
        assert_eq!(leer().unwrap(), antes);
        assert_eq!(hz_validos(CABLE), [125, 250, 500, 1000]);
    }

    #[test]
    fn el_activo_sigue_a_su_dpi() {
        let l = |v: &[u16]| v.iter().map(|&d| [d, d]).collect::<Vec<Nivel>>();
        let antes = l(&[400, 800, 1600]);
        assert_eq!(seguir_activo(&antes, 3, &l(&[800, 1600])), 2); // se quitó uno anterior
        assert_eq!(seguir_activo(&antes, 2, &l(&[400, 900, 1600])), 2); // se editó el activo
        assert_eq!(seguir_activo(&antes, 3, &l(&[400, 800])), 1); // se quitó el activo
        assert_eq!(seguir_activo(&antes, 1, &antes), 1);
        assert_eq!(seguir_activo(&antes, 0, &antes), 1);
    }

    #[test]
    fn regla_udev() {
        let o = orden_permiso();
        assert!(o.starts_with("echo 'KERNEL==") && o.contains("373e") && !o.contains('\n'));
    }

    #[test]
    fn descriptor_real() {
        let d = [6, 255, 255, 9, 0, 161, 1, 9, 0, 21, 0, 37, 1, 0x75, 8, 0x95, 0x40, 0xb1, 2, 0xc0];
        assert_eq!(feature_sin_id(&d), 64);
    }
}
