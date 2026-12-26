# Protocolo del ATTACK SHARK R6

Deducido de `DriverCore.exe` (SHA-256 `781dd570…300b`). USB `373e:0021` (cable) y
`373e:0022` (receptor). Feature report sin ID, de 64 bytes, en la interfaz con ese report.

Posiciones contando el report ID (0) como byte 0:

| Byte | Orden | Respuesta |
|---|---|---|
| 1 | 0 | estado: `A1` = correcto |
| 3 | `02` = mouse, `00` = receptor (solo versión) | |
| 4 | largo de los datos | |
| 5 | clase | la misma |
| 6 | comando (`+80` = leer) | el mismo |
| 7… | datos | datos |

| Clase | Leer | Escribir | Datos desde el byte 7 |
|---|---|---|---|
| 0 | `81` | | firmware, 4 bytes |
| 0 | `83` | | cargando (1), porcentaje |
| 0 | `85` | `05` | perfil activo |
| 1 | `80` | `00` | perfil, polling |
| 1 | `81` | `01` | perfil, cantidad, y por nivel X e Y (16 bits, big-endian) |
| 1 | `82` | `02` | perfil, nivel activo (desde 1) |

Polling: 125=`08` 250=`04` 500=`02` 1000=`01` 2000=`20` 4000=`40` 8000=`80`.
