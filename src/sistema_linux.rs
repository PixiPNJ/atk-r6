//! Acceso al mouse en Linux, por hidraw.
use super::{Buf, CABLE, Canal, RECEPTOR, TAM, VENDOR};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;

pub struct Hidraw(File);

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
pub fn buscar() -> Option<(u32, String)> {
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
    hallados.into_iter().min()
}

pub fn abrir(ruta: &str) -> io::Result<Hidraw> {
    OpenOptions::new().read(true).write(true).open(ruta).map(Hidraw)
}

#[cfg(test)]
mod tests {
    use super::feature_sin_id;

    #[test]
    fn descriptor_real() {
        let d = [6, 255, 255, 9, 0, 161, 1, 9, 0, 21, 0, 37, 1, 0x75, 8, 0x95, 0x40, 0xb1, 2, 0xc0];
        assert_eq!(feature_sin_id(&d), 64);
    }
}
