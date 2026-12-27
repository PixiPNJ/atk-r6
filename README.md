<img src="datos/io.github.PixiPNJ.AtkR6.svg" width="96" alt="">

# AtkR6

Configurador **no oficial** del mouse ATTACK SHARK R6 para Linux: niveles de DPI, polling
rate, batería y versión de firmware. Funciona por cable o con el receptor 2.4G.

*Unofficial Linux configurator for the ATTACK SHARK R6 mouse (DPI stages and polling rate).
The interface is in Spanish.*

![Ventana de AtkR6](capturas/dpi.png)

> Probado con un solo mouse: firmware `00.00.03.01`, USB `373e:0021` (cable) y `373e:0022`
> (receptor). Úsalo bajo tu responsabilidad. Por Bluetooth no se puede configurar.

## Requisitos

Una distro **actual** de 64 bits (x86_64). El AppImage y el instalador se compilan en Ubuntu 26.04 y
necesitan esa versión o una equivalente en adelante, como Fedora 44 o Bazzite al día. No hay soporte
para sistemas más antiguos.

## Instalar

### Flatpak

1. Descarga `AtkR6.flatpak` desde [Releases](https://github.com/PixiPNJ/atk-r6/releases) e instálalo:

   ```sh
   flatpak install --user AtkR6.flatpak
   ```

2. Da acceso al mouse. Un Flatpak no puede hacerlo por sí mismo, y solo hace falta una vez:

   ```sh
   echo 'KERNEL=="hidraw*", SUBSYSTEM=="hidraw", ATTRS{idVendor}=="373e", ATTRS{idProduct}=="0021|0022", MODE="0660", TAG+="uaccess"' | sudo tee /etc/udev/rules.d/60-atk-r6.rules && sudo udevadm control --reload && sudo udevadm trigger --subsystem-match=hidraw --action=add
   ```

3. Desconecta y vuelve a conectar el mouse.

### AppImage

Descarga `AtkR6-x86_64.AppImage`, dale permiso de ejecución y ábrelo. También necesita los pasos
2 y 3 de arriba.

```sh
chmod +x AtkR6-x86_64.AppImage && ./AtkR6-x86_64.AppImage
```

Para tenerlo en el menú con su icono, puedes añadirlo con Gear Lever.

### Instalador

Descarga `atk-r6-linux-x86_64.tar.gz`, descomprímelo y ejecuta `./instalar.sh`. Instala también el
permiso del mouse.

## Uso

```sh
atk-r6                      # ventana
atk-r6 web                  # interfaz en el navegador, solo en este equipo
atk-r6 estado               # muestra la configuración
atk-r6 hz 1000
atk-r6 dpi 800 1600 3200    # de 1 a 6 niveles
atk-r6 nivel 2
```

Con Flatpak, cambia `atk-r6` por `flatpak run io.github.PixiPNJ.AtkR6`.

Para ver una foto en vez del dibujo, guarda un PNG con fondo transparente en
`~/.local/share/atk-r6/mouse.png` (Flatpak: `~/.var/app/io.github.PixiPNJ.AtkR6/data/atk-r6/mouse.png`).

## Permisos del Flatpak

- `--device=all`: el mouse se configura por `/dev/hidraw*` y no hay un permiso más limitado.
- `--share=network`: solo para `atk-r6 web`, que escucha en `127.0.0.1`. La app no se conecta a internet.

## Desarrollo

```sh
cargo test
cargo run -- --simulado     # usa un mouse de prueba
flatpak/compilar.sh         # compila e instala el Flatpak
appimage/compilar.sh        # crea el AppImage (después de cargo build --release)
```

Si cambia `Cargo.lock`, ejecuta `flatpak/generar_fuentes.py`. Para publicar una versión, sube una
etiqueta como `v0.1.0`: GitHub compila y crea la Release. Los comandos del mouse están en
[PROTOCOLO.md](PROTOCOLO.md).

## Licencia

[MIT](LICENSE). Proyecto sin relación con ATTACK SHARK; las marcas son de sus dueños.
Hecho con ayuda de Claude.
