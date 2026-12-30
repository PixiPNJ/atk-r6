//! Acceso al mouse en Windows, por hid.dll. No necesita permisos ni controladores.
use super::{Buf, CABLE, Canal, RECEPTOR, TAM, VENDOR};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::{
    HIDD_ATTRIBUTES, HIDP_CAPS, HIDP_STATUS_SUCCESS, HidD_FreePreparsedData, HidD_GetAttributes,
    HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_SetFeature, HidP_GetCaps,
};

pub struct Hid(File);

impl Canal for Hid {
    fn enviar(&mut self, b: &Buf) -> io::Result<()> {
        // SAFETY: `b` tiene los TAM bytes que se declaran.
        let ok = unsafe { HidD_SetFeature(self.0.as_raw_handle(), b.as_ptr().cast(), TAM as u32) };
        if ok { Ok(()) } else { Err(io::Error::last_os_error()) }
    }
    fn recibir(&mut self) -> io::Result<Buf> {
        let mut b = [0; TAM];
        // SAFETY: igual que en `enviar`.
        let ok =
            unsafe { HidD_GetFeature(self.0.as_raw_handle(), b.as_mut_ptr().cast(), TAM as u32) };
        if ok { Ok(b) } else { Err(io::Error::last_os_error()) }
    }
}

/// Rutas de todas las interfaces HID presentes.
fn rutas() -> Vec<String> {
    let mut texto: Vec<u16> = vec![];
    // SAFETY: los punteros son válidos y el búfer tiene el tamaño que pidió Windows.
    let r = unsafe {
        let mut guid = std::mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let (nulo, modo) = (std::ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
        let mut n = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut n, &guid, nulo, modo) != CR_SUCCESS {
            return vec![];
        }
        texto.resize(n as usize, 0);
        CM_Get_Device_Interface_ListW(&guid, nulo, texto.as_mut_ptr(), n, modo)
    };
    if r != CR_SUCCESS {
        return vec![];
    }
    texto.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// PID si es la interfaz de configuración del R6: la del feature report de 64 bytes.
fn pid_r6(ruta: &str) -> Option<u32> {
    // Sin pedir lectura ni escritura: Windows no deja abrir así el ratón o el teclado.
    let f = OpenOptions::new().access_mode(0).open(ruta).ok()?;
    let h = f.as_raw_handle();
    // SAFETY: `h` sigue abierto y los datos analizados se liberan una sola vez.
    unsafe {
        let mut a: HIDD_ATTRIBUTES = std::mem::zeroed();
        a.Size = size_of::<HIDD_ATTRIBUTES>() as u32;
        if !HidD_GetAttributes(h, &mut a) || a.VendorID as u32 != VENDOR {
            return None;
        }
        let pid = a.ProductID as u32;
        let mut datos = 0;
        if !matches!(pid, CABLE | RECEPTOR) || !HidD_GetPreparsedData(h, &mut datos) {
            return None;
        }
        let mut caps: HIDP_CAPS = std::mem::zeroed();
        let r = HidP_GetCaps(datos, &mut caps);
        HidD_FreePreparsedData(datos);
        (r == HIDP_STATUS_SUCCESS && caps.FeatureReportByteLength as usize == TAM).then_some(pid)
    }
}

/// Si están el cable y el receptor, gana el cable.
pub fn buscar() -> Option<(u32, String)> {
    rutas().into_iter().filter_map(|r| pid_r6(&r).map(|pid| (pid, r))).min()
}

pub fn abrir(ruta: &str) -> io::Result<Hid> {
    OpenOptions::new().read(true).write(true).open(ruta).map(Hid)
}
