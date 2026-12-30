//! Icono y datos del ejecutable. Sin «requireAdministrator»: se instala solo para el usuario.
fn main() {
    println!("cargo:rerun-if-changed=../interfaz/AtkR6.exe");
    println!("cargo:rerun-if-changed=../interfaz/lib/atk_r6_nucleo.dll");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../interfaz/icono.ico")
        .set("ProductName", "AtkR6")
        .set("FileDescription", "Instalador de AtkR6")
        .set("LegalCopyright", "© 2026 PixiPNJ")
        .set_manifest(
            r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
</windowsSettings></application></assembly>"#,
        );
    r.compile().expect("no pude añadir los recursos");
}
