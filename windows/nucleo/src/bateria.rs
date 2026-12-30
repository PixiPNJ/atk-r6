//! Estima el tiempo de uso que queda. El mouse solo informa el porcentaje, y con saltos de ±1,
//! así que se mide cuánto tiempo despierto tarda en bajar varios puntos.
use serde_json::{Value, json};

/// Desde este porcentaje el icono se pone rojo.
pub const BAJA: u8 = 20;
/// Puntos que debe bajar para tomar una medida.
const TRAMO: u8 = 3;

#[derive(Default)]
pub struct Estimador {
    referencia: Option<u8>,
    segundos: f64,         // de uso desde la referencia
    por_punto: Option<f64>, // segundos de uso por cada 1 %
}

impl Estimador {
    /// Anota una lectura; `uso` son los segundos despierto desde la anterior.
    pub fn anotar(&mut self, porcentaje: u8, cargando: bool, uso: f64) {
        let Some(r) = self.referencia.filter(|r| !cargando && porcentaje < r + TRAMO) else {
            (self.referencia, self.segundos) = ((!cargando).then_some(porcentaje), 0.0);
            return;
        };
        self.segundos += uso;
        if porcentaje + TRAMO <= r {
            let medida = self.segundos / (r - porcentaje) as f64;
            // Una bajada casi sin uso (días apagado) no dice nada del consumo.
            if medida >= 30.0 {
                self.por_punto = Some(self.por_punto.map_or(medida, |p| p * 0.7 + medida * 0.3));
            }
            (self.referencia, self.segundos) = (Some(porcentaje), 0.0);
        }
    }

    pub fn minutos(&self, porcentaje: u8) -> Option<u32> {
        self.por_punto.map(|p| (p * porcentaje as f64 / 60.0) as u32)
    }

    pub fn json(&self) -> Value {
        json!({"referencia": self.referencia, "segundos": self.segundos, "por_punto": self.por_punto})
    }

    pub fn de_json(v: &Value) -> Self {
        let positivo = |k: &str| v[k].as_f64().filter(|x| x.is_finite() && *x >= 0.0);
        Estimador {
            referencia: v["referencia"].as_u64().filter(|x| *x <= 100).map(|x| x as u8),
            segundos: positivo("segundos").unwrap_or(0.0),
            por_punto: positivo("por_punto"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estima_con_el_uso() {
        let mut e = Estimador::default();
        for p in [93, 94, 92, 93, 92, 91] {
            e.anotar(p, false, 600.0); // vaivenes de ±1: aún sin medida
            assert_eq!(e.minutos(p), None);
        }
        e.anotar(90, false, 600.0);
        // 6 lecturas de 600 s para bajar de 93 a 90: 1200 s por punto
        assert_eq!(e.minutos(90), Some(1800));
        let copia = Estimador::de_json(&e.json());
        assert_eq!(copia.minutos(90), Some(1800));
        e.anotar(95, true, 60.0); // cargar no cambia lo aprendido
        e.anotar(96, false, 60.0);
        assert_eq!((e.minutos(100), e.segundos), (Some(2000), 0.0));
        e.anotar(80, false, 5.0); // estuvo guardado: se descarta
        assert_eq!(e.minutos(90), Some(1800));
        assert_eq!(Estimador::de_json(&Value::Null).minutos(50), None);
    }
}
