//! Ventana de escritorio.
use crate::protocolo::{
    self, Cambio, DPI_MAX, DPI_MIN, DPI_PASO, Estado, MAX_NIVELES, Nivel, Res, aplicar, conexion,
};
use eframe::egui::{
    self, Align2, Button, Color32, CornerRadius, CursorIcon, DragValue, FontId, Frame, Id, Mesh,
    Painter, Pos2, Rect, Response, RichText, Sense, Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const FONDO: Color32 = Color32::from_rgb(11, 13, 16);
const PANEL: Color32 = Color32::from_rgb(20, 23, 28);
const ALTO: Color32 = Color32::from_rgb(32, 37, 45);
const LINEA: Color32 = Color32::from_rgb(45, 51, 61);
const TEXTO: Color32 = Color32::from_rgb(242, 244, 247);
const TENUE: Color32 = Color32::from_rgb(150, 160, 174);
const ACENTO: Color32 = Color32::from_rgb(0, 194, 255);
const SOBRE_ACENTO: Color32 = Color32::from_rgb(3, 22, 32);
const ERROR: Color32 = Color32::from_rgb(255, 128, 118);

/// Se genera con: rsvg-convert -w 256 datos/ID.svg -o datos/ID.png
const ICONO: &[u8] = include_bytes!("../datos/io.github.PixiPNJ.AtkR6.png");

#[derive(Clone, Copy, PartialEq)]
enum Seccion {
    Dpi,
    Hz,
    Dispositivo,
}

enum Aviso {
    Nada,
    Bien(&'static str),
    Mal(String),
}

struct App {
    seccion: Seccion,
    estado: Option<Estado>,
    niveles: Vec<Nivel>, // copia editable; se guarda con el botón
    aviso: Aviso,
    trabajando: bool,
    foto: Option<egui::TextureHandle>,
    icono: Option<egui::TextureHandle>,
    acerca: bool,
    ultimo: Instant,
    revisado: Instant,
    tx: Sender<(bool, Res<Estado>)>,
    rx: Receiver<(bool, Res<Estado>)>,
}

pub fn abrir() -> Res<()> {
    // Sin esto, eframe pone su propio logo en la barra de título.
    let icono = eframe::icon_data::from_png_bytes(ICONO).map_err(|e| e.to_string())?;
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AtkR6")
            .with_icon(icono)
            .with_app_id("io.github.PixiPNJ.AtkR6")
            .with_inner_size([1040.0, 700.0])
            .with_min_inner_size([880.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native("atk-r6", opciones, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
        .map_err(|e| format!("No pude abrir la ventana ({e}). Prueba con: atk-r6 web"))
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        estilo(ctx);
        let (tx, rx) = channel();
        let mut app = App {
            seccion: match std::env::var("ATK_R6_SECCION").as_deref() {
                Ok("hz") => Seccion::Hz,
                Ok("dispositivo") => Seccion::Dispositivo,
                _ => Seccion::Dpi,
            },
            estado: None,
            niveles: vec![],
            aviso: Aviso::Nada,
            trabajando: false,
            foto: crate::foto().and_then(|f| textura(ctx, "mouse", &f)),
            icono: textura(ctx, "icono", ICONO),
            acerca: std::env::var("ATK_R6_SECCION").as_deref() == Ok("acerca"),
            ultimo: Instant::now(),
            revisado: Instant::now(),
            tx,
            rx,
        };
        if protocolo::SIMULADO.load(std::sync::atomic::Ordering::Relaxed) {
            app.recibir(false, protocolo::leer()); // listo desde el primer cuadro, para capturas
        } else {
            app.pedir(ctx, None);
        }
        app
    }

    /// Habla con el mouse en otro hilo para no congelar la ventana.
    fn pedir(&mut self, ctx: &egui::Context, cambio: Option<Cambio>) {
        if self.trabajando {
            return;
        }
        self.trabajando = true;
        if cambio.is_some() {
            self.aviso = Aviso::Nada;
        }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = match &cambio {
                Some(c) => aplicar(c),
                None => protocolo::leer(),
            };
            let _ = tx.send((cambio.is_some(), r));
            ctx.request_repaint();
        });
    }

    fn sin_guardar(&self) -> bool {
        self.estado.as_ref().is_some_and(|e| e.niveles != self.niveles)
    }

    fn recibir(&mut self, era_cambio: bool, r: Res<Estado>) {
        self.trabajando = false;
        self.ultimo = Instant::now();
        match r {
            Ok(e) => {
                // No borrar los DPI que se están editando; para eso está "Deshacer".
                if !self.sin_guardar() {
                    self.niveles = e.niveles.clone();
                }
                self.estado = Some(e);
                self.aviso = if era_cambio { Aviso::Bien("Guardado en el mouse") } else { Aviso::Nada };
            }
            Err(m) => {
                if !era_cambio {
                    self.estado = None;
                }
                self.aviso = Aviso::Mal(m);
            }
        }
    }

    fn logica(&mut self, ctx: &egui::Context) {
        while let Ok((cambio, r)) = self.rx.try_recv() {
            self.recibir(cambio, r);
        }
        if self.estado.is_none() && !self.trabajando {
            let espera = Duration::from_secs(3);
            if self.ultimo.elapsed() >= espera {
                self.pedir(ctx, None);
            } else {
                ctx.request_repaint_after(espera - self.ultimo.elapsed());
            }
        } else if let Some(e) = self.estado.as_ref().filter(|_| !self.trabajando) {
            // Detectar si se desconectó o cambió entre cable y receptor.
            let cada = Duration::from_secs(2);
            if self.revisado.elapsed() >= cada {
                self.revisado = Instant::now();
                if protocolo::conectado() != Some(e.pid) {
                    self.pedir(ctx, None);
                }
            }
            ctx.request_repaint_after(cada);
        }
    }

    fn dibujar(&mut self, ui: &mut Ui) {
        egui::Panel::top("barra")
            .exact_size(64.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(PANEL).inner_margin(egui::Margin::symmetric(24, 0)))
            .show(ui, |ui| self.barra(ui));
        if self.acerca {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(FONDO))
                .show(ui, |ui| self.acerca_de(ui));
            return;
        }
        let Some(e) = self.estado.clone() else {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(FONDO))
                .show(ui, |ui| self.desconectado(ui));
            return;
        };
        egui::Panel::left("menu")
            .exact_size(190.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(FONDO).inner_margin(16))
            .show(ui, |ui| self.menu(ui));
        egui::Panel::bottom("controles")
            .exact_size(270.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(PANEL).inner_margin(24))
            .show(ui, |ui| match self.seccion {
                Seccion::Dpi => self.dpi(ui, &e),
                Seccion::Hz => self.hz(ui, &e),
                Seccion::Dispositivo => self.dispositivo(ui, &e),
            });
        egui::CentralPanel::default()
            .frame(Frame::new().fill(FONDO))
            .show(ui, |ui| self.portada(ui, &e));
    }

    fn barra(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new("ATTACK SHARK").size(15.0).color(TENUE));
            ui.label(RichText::new("R6").size(21.0).color(TEXTO));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.trabajando, Button::new("Actualizar")).clicked() {
                    self.pedir(ui.ctx(), None);
                }
                if ui.button(if self.acerca { "Volver" } else { "Acerca de" }).clicked() {
                    self.acerca = !self.acerca;
                }
                if let Some(e) = &self.estado {
                    ui.add_space(12.0);
                    ui.label(format!("{}%", e.bateria));
                    let (r, resp) = ui.allocate_exact_size(vec2(30.0, 14.0), Sense::hover());
                    pila(ui.painter(), r, e);
                    resp.on_hover_text(if e.cargando { "Cargando" } else { "Batería" });
                    ui.add_space(12.0);
                    ui.label(RichText::new(conexion(e.pid)).color(TENUE));
                }
            });
        });
    }

    fn menu(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        for (s, nombre) in [
            (Seccion::Dpi, "Sensibilidad"),
            (Seccion::Hz, "Polling rate"),
            (Seccion::Dispositivo, "Dispositivo"),
        ] {
            let (r, resp) = ui.allocate_exact_size(vec2(158.0, 44.0), Sense::click());
            let activo = self.seccion == s;
            let resp = accesible(resp, nombre, activo).on_hover_cursor(CursorIcon::PointingHand);
            if activo || resp.hovered() || resp.has_focus() {
                ui.painter().rect_filled(r, 8, if activo { ALTO } else { PANEL });
            }
            let color = if activo { TEXTO } else { TENUE };
            if activo {
                let marca = Rect::from_center_size(pos2(r.left() + 3.0, r.center().y), vec2(3.0, 20.0));
                ui.painter().rect_filled(marca, 2, ACENTO);
            }
            let punto = pos2(r.left() + 18.0, r.center().y);
            ui.painter().text(punto, Align2::LEFT_CENTER, nombre, FontId::proportional(16.0), color);
            if resp.clicked() {
                self.seccion = s;
            }
        }
    }

    fn acerca_de(&self, ui: &mut Ui) {
        ui.add_space((ui.available_height() / 2.0 - 210.0).max(16.0));
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 10.0;
            if let Some(i) = &self.icono {
                ui.image((i.id(), vec2(144.0, 144.0)));
            }
            ui.label(RichText::new("AtkR6").size(32.0).color(TEXTO));
            ui.label(RichText::new(format!("Versión {}", crate::VERSION)).color(TENUE));
            ui.add_space(6.0);
            ui.label("Configurador para Linux del mouse ATTACK SHARK R6.");
            ui.label(RichText::new("Proyecto no oficial, sin relación con ATTACK SHARK.").color(TENUE));
            ui.add_space(6.0);
            for (texto, url) in [
                ("Código en GitHub", crate::REPO.to_owned()),
                ("Informar de un problema", format!("{}/issues", crate::REPO)),
            ] {
                if ui.add_sized([230.0, 34.0], Button::new(texto)).on_hover_text(&url).clicked() {
                    crate::abrir_enlace(&url);
                }
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new("© 2026 PixiPNJ · Licencia MIT · Hecho con ayuda de Claude").size(13.5).color(TENUE),
            );
        });
    }

    fn desconectado(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let mouse = Rect::from_center_size(r.center() - vec2(0.0, 70.0), vec2(170.0, 320.0));
        self.mouse(ui.painter(), mouse, 0.0);
        let abajo = Rect::from_center_size(pos2(r.center().x, mouse.bottom() + 100.0), vec2(560.0, 150.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(abajo), |ui| {
            ui.vertical_centered(|ui| match &self.aviso {
                Aviso::Mal(m) => {
                    ui.label(RichText::new(m).size(16.0));
                    ui.add_space(6.0);
                    if m == protocolo::SIN_PERMISO {
                        if ui.button("Copiar comando").clicked() {
                            ui.ctx().copy_text(protocolo::orden_permiso());
                        }
                        ui.add_space(6.0);
                    }
                    ui.label(RichText::new("Lo vuelvo a intentar cada pocos segundos.").color(TENUE));
                }
                _ => {
                    ui.label(RichText::new("Buscando el mouse…").size(16.0));
                }
            });
        });
    }

    /// Mitad superior: el valor principal y el dibujo del mouse.
    fn portada(&self, ui: &mut Ui, e: &Estado) {
        let r = ui.max_rect();
        let dpi = e.niveles.get(e.activo.wrapping_sub(1)).map_or(0, |n| n[0]);
        let (valor, unidad, nota) = match self.seccion {
            Seccion::Dpi => (dpi.to_string(), "DPI", format!("Nivel {} en uso", e.activo)),
            Seccion::Hz => match e.hz {
                Some(h) => (h.to_string(), "Hz", format!("Una lectura cada {}", intervalo(h))),
                None => ("—".into(), "Hz", "Valor desconocido".into()),
            },
            Seccion::Dispositivo => (
                e.bateria.to_string(),
                "%",
                if e.cargando { "Batería, cargando".into() } else { "Batería".into() },
            ),
        };
        let p = ui.painter();
        let x = r.left() + 28.0;
        let y = r.center().y;
        let g = p.text(pos2(x, y), Align2::LEFT_CENTER, valor, FontId::proportional(92.0), TEXTO);
        p.text(
            pos2(g.right() + 10.0, g.bottom() - 21.0),
            Align2::LEFT_BOTTOM,
            unidad,
            FontId::proportional(24.0),
            ACENTO,
        );
        p.text(pos2(x + 4.0, g.bottom() - 2.0), Align2::LEFT_TOP, nota, FontId::proportional(16.0), TENUE);

        let alto = (r.height() - 40.0).min(400.0);
        let mouse =
            Rect::from_center_size(pos2(r.left() + r.width() * 0.72, y), vec2(alto * 0.53, alto));
        let brillo = ui.ctx().animate_bool(Id::unique("brillo"), !self.trabajando);
        self.mouse(p, mouse, 0.35 + 0.65 * brillo);
    }

    /// Foto del R6; si no se pudiera cargar, el dibujo.
    fn mouse(&self, p: &Painter, r: Rect, brillo: f32) {
        halo(p, r, brillo);
        let Some(foto) = &self.foto else { return dibujar_mouse(p, r, brillo) };
        let t = foto.resolution_vec2();
        let r = Rect::from_center_size(r.center(), t * (r.height() / t.y));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        p.image(foto.id(), r, uv, Color32::WHITE.gamma_multiply(if brillo > 0.0 { 1.0 } else { 0.45 }));
    }

    fn titulo(&self, ui: &mut Ui, texto: &str, derecha: impl FnOnce(&mut Ui)) {
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            // Primero los botones; el aviso se recorta al espacio que quede.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                derecha(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(texto).size(18.0));
                    ui.add_space(6.0);
                    let (m, color) = match &self.aviso {
                        _ if self.trabajando => ("Hablando con el mouse…", TENUE),
                        Aviso::Nada => return,
                        Aviso::Bien(m) => (*m, ACENTO),
                        Aviso::Mal(m) => (m.as_str(), ERROR),
                    };
                    ui.add(egui::Label::new(RichText::new(m).color(color)).truncate()).on_hover_text(m);
                });
            });
        });
        ui.add_space(8.0);
    }

    fn dpi(&mut self, ui: &mut Ui, e: &Estado) {
        let sucio = self.sin_guardar();
        let (mut guardar, mut deshacer, mut agregar) = (false, false, false);
        let libre = !self.trabajando;
        let hueco = self.niveles.len() < MAX_NIVELES;
        self.titulo(ui, "Niveles de DPI", |ui| {
            guardar = ui.add_enabled(sucio && libre, principal("Guardar")).clicked();
            if sucio {
                deshacer = ui.add_enabled(libre, Button::new("Deshacer")).clicked();
            }
            agregar = ui.add_enabled(hueco && libre, Button::new("Agregar nivel")).clicked();
        });
        self.pista(ui, e, sucio);
        ui.add_space(10.0);

        let (mut usar, mut quitar) = (None, None);
        let total = self.niveles.len();
        let ancho = (ui.available_width() - 10.0 * (MAX_NIVELES as f32 - 1.0)) / MAX_NIVELES as f32;
        let fila = ui.available_rect_before_wrap();
        ui.scope(|ui| {
            for (i, n) in self.niveles.iter_mut().enumerate() {
                let en_uso = !sucio && i + 1 == e.activo;
                let r = Rect::from_min_size(
                    fila.min + vec2(i as f32 * (ancho + 10.0), 0.0),
                    vec2(ancho, 84.0),
                );
                let borde = Stroke::new(1.0, if en_uso { ACENTO } else { LINEA });
                ui.painter().rect(r, 8, FONDO, borde, StrokeKind::Inside);
                let dentro = egui::UiBuilder::new()
                    .id_salt(i)
                    .max_rect(r.shrink(8.0))
                    .layout(egui::Layout::top_down(egui::Align::Min));
                ui.scope_builder(dentro, |ui| {
                    ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                    let mut v = n[0];
                    let campo = DragValue::new(&mut v).range(DPI_MIN..=DPI_MAX).speed(50.0);
                    let alto = vec2(ui.available_width(), 34.0);
                    if ui.add_enabled(libre, campo_ancho(campo, alto)).changed() {
                        let v = ajustar(v as f32);
                        *n = [v, v];
                    }
                    ui.horizontal(|ui| {
                        ui.spacing_mut().button_padding.x = 6.0;
                        let texto = if en_uso { "En uso" } else { "Usar" };
                        let b = ui.add_enabled(libre && !sucio && !en_uso, Button::new(texto).small());
                        if b.on_disabled_hover_text(if sucio {
                            "Guarda los cambios primero"
                        } else {
                            "Es el nivel activo"
                        }).clicked() {
                            usar = Some(i + 1);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let b = ui.add_enabled(libre && total > 1, Button::new("×").small());
                            if b.on_hover_text("Quitar nivel").clicked() {
                                quitar = Some(i);
                            }
                        });
                    });
                });
            }
        });
        if let Some(i) = quitar {
            self.niveles.remove(i);
        }
        if agregar {
            self.niveles.push(nivel_nuevo(&self.niveles));
        }
        if deshacer {
            self.niveles = e.niveles.clone();
        }
        if guardar {
            self.pedir(ui.ctx(), Some(Cambio::Dpi(self.niveles.clone())));
        }
        if let Some(n) = usar {
            self.pedir(ui.ctx(), Some(Cambio::Activo(n)));
        }
    }

    /// Escala logarítmica con un punto arrastrable por nivel.
    fn pista(&mut self, ui: &mut Ui, e: &Estado, sucio: bool) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 66.0), Sense::hover());
        let (x0, x1, y) = (r.left() + 14.0, r.right() - 14.0, r.top() + 24.0);
        let a_x = |v: u16| x0 + (x1 - x0) * fraccion(v);
        let p = ui.painter().clone();
        let base = Rect::from_min_max(pos2(x0, y - 2.0), pos2(x1, y + 2.0));
        p.rect_filled(base, 2, LINEA);
        for v in [50, 100, 200, 400, 800, 1600, 3200, 6400, 12800, 25600, 42000] {
            let x = a_x(v);
            p.line_segment([pos2(x, y + 12.0), pos2(x, y + 17.0)], Stroke::new(1.0, LINEA));
            p.text(pos2(x, y + 20.0), Align2::CENTER_TOP, v, FontId::proportional(12.5), TENUE);
        }
        for (i, n) in self.niveles.iter_mut().enumerate() {
            let centro = pos2(a_x(n[0]), y);
            let zona = Rect::from_center_size(centro, Vec2::splat(28.0));
            let sentido = if self.trabajando { Sense::hover() } else { Sense::drag() };
            let resp = ui
                .interact(zona, Id::unique(("punto", i)), sentido)
                .on_hover_cursor(CursorIcon::ResizeHorizontal);
            if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
                let f = ((m.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                let v = ajustar(DPI_MIN as f32 * (DPI_MAX as f32 / DPI_MIN as f32).powf(f));
                *n = [v, v];
            }
            let centro = pos2(a_x(n[0]), y);
            let en_uso = !sucio && i + 1 == e.activo;
            let radio = if resp.hovered() || resp.dragged() { 13.0 } else { 11.0 };
            let (fondo, letra) = if en_uso { (ACENTO, SOBRE_ACENTO) } else { (ALTO, TEXTO) };
            p.circle(centro, radio, fondo, Stroke::new(1.5, if en_uso { ACENTO } else { TENUE }));
            p.text(centro, Align2::CENTER_CENTER, i + 1, FontId::proportional(13.0), letra);
        }
    }

    fn hz(&mut self, ui: &mut Ui, e: &Estado) {
        self.titulo(ui, "Lecturas por segundo", |_| {});
        let validos = protocolo::hz_validos(e.pid);
        let n = validos.len() as f32;
        let ancho = ((ui.available_width() - 10.0 * (n - 1.0)) / n).min(150.0);
        let mut nuevo = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for h in validos {
                let sentido = if self.trabajando { Sense::hover() } else { Sense::click() };
                let (r, resp) = ui.allocate_exact_size(vec2(ancho, 84.0), sentido);
                let activo = e.hz == Some(h);
                let resp = accesible(resp, &format!("{h} Hz"), activo)
                    .on_hover_cursor(CursorIcon::PointingHand);
                let (fondo, letra, sub) = match (activo, resp.hovered() || resp.has_focus()) {
                    (true, _) => (ACENTO, SOBRE_ACENTO, SOBRE_ACENTO),
                    (_, true) => (ALTO, TEXTO, TENUE),
                    _ => (FONDO, TEXTO, TENUE),
                };
                let borde = Stroke::new(1.0, if activo { ACENTO } else { LINEA });
                let p = ui.painter();
                p.rect(r, 8, fondo, borde, StrokeKind::Inside);
                let c = r.center();
                p.text(c - vec2(0.0, 10.0), Align2::CENTER_CENTER, h, FontId::proportional(24.0), letra);
                p.text(c + vec2(0.0, 16.0), Align2::CENTER_CENTER, intervalo(h), FontId::proportional(13.0), sub);
                if resp.clicked() && !activo {
                    nuevo = Some(h);
                }
            }
        });
        ui.add_space(16.0);
        ui.label(
            RichText::new(if e.pid == protocolo::CABLE {
                "Por cable el máximo es 1000 Hz. Con el receptor 2.4G llega a 8000 Hz."
            } else {
                "Más de 1000 Hz gasta más batería y exige más al procesador."
            })
            .color(TENUE),
        );
        if let Some(h) = nuevo {
            self.pedir(ui.ctx(), Some(Cambio::Hz(h)));
        }
    }

    fn dispositivo(&mut self, ui: &mut Ui, e: &Estado) {
        self.titulo(ui, "Conexión y firmware", |_| {});
        egui::Grid::new("datos").num_columns(2).spacing([48.0, 12.0]).show(ui, |ui| {
            let sin = if e.pid == protocolo::CABLE { "Conéctalo para leer su versión" } else { "No se pudo leer" };
            for (k, v) in [
                ("Conexión", conexion(e.pid)),
                ("Firmware del mouse", &e.firmware),
                ("Firmware del receptor", e.receptor.as_deref().unwrap_or(sin)),
                ("Perfil activo", &e.perfil.to_string()),
            ] {
                ui.label(RichText::new(k).color(TENUE));
                ui.label(v);
                ui.end_row();
            }
        });
        if e.receptor.is_some() {
            ui.add_space(14.0);
            if e.firmware_coincide() {
                ui.label(RichText::new("Las versiones del mouse y del receptor coinciden.").color(TENUE));
            } else {
                ui.label(RichText::new("Las versiones del mouse y del receptor no coinciden.").color(ERROR));
            }
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.logica(ctx);
    }
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        self.dibujar(ui);
    }
}

fn estilo(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|s| {
        for (_, f) in s.text_styles.iter_mut() {
            f.size = 15.0;
        }
        s.spacing.button_padding = vec2(14.0, 7.0);
        let v = &mut s.visuals;
        v.panel_fill = FONDO;
        v.window_fill = PANEL;
        v.extreme_bg_color = FONDO;
        v.override_text_color = None;
        v.selection.bg_fill = ACENTO.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, TEXTO);
        let w = &mut v.widgets;
        for (e, fondo, borde) in [
            (&mut w.noninteractive, PANEL, LINEA),
            (&mut w.inactive, ALTO, ALTO),
            (&mut w.hovered, LINEA, TENUE),
            (&mut w.active, LINEA, ACENTO),
            (&mut w.open, ALTO, LINEA),
        ] {
            e.bg_fill = fondo;
            e.weak_bg_fill = fondo;
            e.bg_stroke = Stroke::new(1.0, borde);
            e.fg_stroke = Stroke::new(1.0, TEXTO);
            e.corner_radius = CornerRadius::same(7);
            e.expansion = 0.0;
        }
    });
}

fn principal(texto: &str) -> Button<'_> {
    Button::new(RichText::new(texto).color(SOBRE_ACENTO)).fill(ACENTO)
}

fn campo_ancho(d: DragValue<'_>, tam: Vec2) -> impl egui::Widget + '_ {
    move |ui: &mut Ui| {
        ui.style_mut().text_styles.insert(egui::TextStyle::Button, FontId::proportional(20.0));
        ui.add_sized(tam, d)
    }
}

/// Nombre para lectores de pantalla en los controles dibujados a mano.
fn accesible(r: Response, nombre: &str, activo: bool) -> Response {
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, activo, nombre)
    });
    r
}

fn intervalo(hz: u32) -> String {
    format!("{} ms", 1000.0 / hz as f32).replace('.', ",")
}

fn fraccion(v: u16) -> f32 {
    (v.max(DPI_MIN) as f32 / DPI_MIN as f32).ln() / (DPI_MAX as f32 / DPI_MIN as f32).ln()
}

fn ajustar(v: f32) -> u16 {
    let paso = DPI_PASO as f32;
    ((v / paso).round() * paso).clamp(DPI_MIN as f32, DPI_MAX as f32) as u16
}

/// Un DPI habitual que no esté en la lista, para que su punto no tape a otro.
fn nivel_nuevo(n: &[Nivel]) -> Nivel {
    let libre = |v: &u16| n.iter().all(|x| x[0] != *v);
    let v = [800, 1600, 400, 3200, 6400, 12800].into_iter().find(libre).unwrap_or(800);
    [v, v]
}

fn pila(p: &Painter, r: Rect, e: &Estado) {
    let caja = Rect::from_min_max(r.min, r.max - vec2(3.0, 0.0));
    p.rect_stroke(caja, 3, Stroke::new(1.2, TENUE), StrokeKind::Inside);
    p.rect_filled(Rect::from_center_size(pos2(r.right() - 1.5, r.center().y), vec2(2.0, 6.0)), 1, TENUE);
    let mut carga = caja.shrink(3.0);
    carga.set_width(carga.width() * e.bateria.min(100) as f32 / 100.0);
    p.rect_filled(carga, 1, if e.bateria <= 20 && !e.cargando { ERROR } else { ACENTO });
}

/// Medio ancho del mouse (0..1) a la altura `t` (0 = frente, 1 = palma).
fn silueta(t: f32) -> f32 {
    const P: [(f32, f32); 7] = [
        (0.00, 0.80), (0.12, 0.90), (0.30, 0.88), (0.45, 0.86), (0.60, 0.94), (0.74, 1.00), (0.88, 1.00),
    ];
    if t > 0.74 {
        return (1.0 - ((t - 0.74) / 0.26).powf(2.3)).max(0.0).sqrt(); // palma redondeada
    }
    let i = P.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(P.len() - 2);
    let (a, b) = (P[i], P[i + 1]);
    let pend = |k: usize| {
        let (l, r) = (P[k.saturating_sub(1)], P[(k + 1).min(P.len() - 1)]);
        (r.1 - l.1) / (r.0 - l.0)
    };
    let (h, u) = (b.0 - a.0, (t - a.0) / (b.0 - a.0));
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * a.1
        + (u3 - 2.0 * u2 + u) * h * pend(i)
        + (3.0 * u2 - 2.0 * u3) * b.1
        + (u3 - u2) * h * pend(i + 1)
}

/// Reparte las filas con más detalle hacia la palma, donde la curva es cerrada.
fn altura(x: f32) -> f32 {
    1.0 - (1.0 - x).powf(1.8)
}

/// Punto de la superficie: `u` de -1 (izquierda) a 1, `t` de 0 (frente) a 1.
fn punto(r: Rect, u: f32, t: f32) -> Pos2 {
    let y = t + 0.035 * u * u * (1.0 - t).powi(3); // frente ligeramente curvo
    pos2(r.center().x + u * silueta(t) * r.width() / 2.0, r.top() + y * r.height())
}

fn textura(ctx: &egui::Context, nombre: &str, png: &[u8]) -> Option<egui::TextureHandle> {
    let i = eframe::icon_data::from_png_bytes(png).ok()?;
    let img = egui::ColorImage::from_rgba_unmultiplied([i.width as usize, i.height as usize], &i.rgba);
    Some(ctx.load_texture(nombre, img, egui::TextureOptions::LINEAR))
}

fn halo(p: &Painter, r: Rect, brillo: f32) {
    let c = r.center();
    let mut halo = Mesh::default();
    halo.colored_vertex(c, ACENTO.gamma_multiply(0.30 * brillo));
    for i in 0..=64 {
        let a = i as f32 / 64.0 * std::f32::consts::TAU;
        halo.colored_vertex(c + vec2(a.cos() * r.height() * 0.62, a.sin() * r.height() * 0.62), Color32::TRANSPARENT);
        if i > 0 {
            halo.add_triangle(0, i, i + 1);
        }
    }
    p.add(Shape::mesh(halo));
}

fn dibujar_mouse(p: &Painter, r: Rect, brillo: f32) {
    // Cuerpo con sombreado
    const F: u32 = 72;
    const C: u32 = 32;
    let mut m = Mesh::default();
    for f in 0..=F {
        for k in 0..=C {
            let (t, u) = (altura(f as f32 / F as f32), k as f32 / C as f32 * 2.0 - 1.0);
            let lomo = (1.0 - u.abs().powf(2.6)).max(0.0);
            let luz = (-((u + 0.28).powi(2) * 3.5 + (t - 0.30).powi(2) * 5.0)).exp();
            let g = 14.0 + 30.0 * lomo + 40.0 * luz - 12.0 * t;
            let g = |x: f32| (g * x) as u8;
            m.colored_vertex(punto(r, u, t), Color32::from_rgb(g(0.94), g(1.0), g(1.12)));
            if f > 0 && k > 0 {
                let (i, a) = (f * (C + 1) + k, C + 1);
                m.add_triangle(i, i - 1, i - a);
                m.add_triangle(i - 1, i - a - 1, i - a);
            }
        }
    }
    p.add(Shape::mesh(m));
    let mut contorno: Vec<Pos2> = (0..=60).map(|i| punto(r, -1.0, altura(i as f32 / 60.0))).collect();
    contorno.extend((0..=60).rev().map(|i| punto(r, 1.0, altura(i as f32 / 60.0))));
    contorno.extend((0..=24).rev().map(|i| punto(r, i as f32 / 12.0 - 1.0, 0.0)));
    p.add(Shape::closed_line(contorno, Stroke::new(1.5, Color32::from_rgb(78, 88, 103))));

    // Juntas: botones principales y laterales
    let junta = Stroke::new(1.6, Color32::from_rgb(7, 9, 12));
    let curva = |a: (f32, f32), b: (f32, f32), panza: f32| -> Vec<Pos2> {
        (0..=24).map(|i| {
            let s = i as f32 / 24.0;
            punto(r, a.0 + (b.0 - a.0) * s, a.1 + (b.1 - a.1) * s + panza * 4.0 * s * (1.0 - s))
        }).collect()
    };
    p.line(curva((0.0, 0.0), (0.0, 0.42), 0.0), junta);
    p.line(curva((-0.99, 0.40), (0.99, 0.40), 0.035), junta);
    for (a, b) in [(0.31, 0.415), (0.43, 0.535)] {
        let mut l = curva((-0.985, a), (-0.985, b), 0.0);
        l.extend(curva((-0.86, b), (-0.86, a), 0.0));
        p.add(Shape::Path(egui::epaint::PathShape {
            points: l,
            closed: true,
            fill: Color32::from_rgb(44, 50, 60),
            stroke: junta.into(),
        }));
    }
    // Rueda y botón central
    let w = r.width();
    let hueco = Rect::from_center_size(punto(r, 0.0, 0.17), vec2(w * 0.13, r.height() * 0.17));
    p.rect_filled(hueco, 12, Color32::from_rgb(6, 8, 10));
    let rueda = hueco.shrink2(vec2(w * 0.025, r.height() * 0.018));
    p.rect_filled(rueda, 6, Color32::from_rgb(58, 65, 77));
    for i in 1..8 {
        let y = rueda.top() + rueda.height() * i as f32 / 8.0;
        p.line_segment([pos2(rueda.left() + 1.5, y), pos2(rueda.right() - 1.5, y)], Stroke::new(1.0, FONDO));
    }
    let luz = Rect::from_center_size(punto(r, 0.0, 0.325), vec2(w * 0.05, r.height() * 0.05));
    p.rect_filled(luz, 4, Color32::from_rgb(58, 65, 77).lerp_to_gamma(ACENTO, brillo));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icono_valido() {
        let i = eframe::icon_data::from_png_bytes(ICONO).unwrap();
        assert_eq!((i.width, i.height), (256, 256));
    }

    #[test]
    fn escala_dpi() {
        assert_eq!((fraccion(50), fraccion(42000)), (0.0, 1.0));
        assert_eq!(ajustar(824.0), 800);
        assert_eq!(ajustar(826.0), 850);
        assert_eq!((ajustar(1.0), ajustar(99999.0)), (50, 42000));
        assert_eq!(intervalo(8000), "0,125 ms");
    }

    #[test]
    fn conserva_dpi_sin_guardar() {
        let ctx = egui::Context::default();
        protocolo::SIMULADO.store(true, std::sync::atomic::Ordering::Relaxed);
        let mut a = App::new(&ctx);
        let e = Estado {
            pid: protocolo::RECEPTOR, firmware: "00.00.03.01".into(), receptor: None, cargando: false,
            bateria: 50, perfil: 1, hz: Some(1000), niveles: vec![[800, 800]], activo: 1,
        };
        a.recibir(false, Ok(e.clone()));
        a.niveles.push([1600, 1600]);
        a.recibir(true, Ok(Estado { hz: Some(500), ..e.clone() }));
        assert_eq!(a.niveles.len(), 2);
        a.recibir(false, Ok(e.clone()));
        assert_eq!(a.niveles.len(), 2);
        a.niveles = e.niveles.clone(); // deshacer
        a.recibir(false, Ok(Estado { niveles: vec![[400, 400]], ..e }));
        assert_eq!(a.niveles, [[400, 400]]);
        assert_eq!(nivel_nuevo(&[[800, 800], [1600, 1600]]), [400, 400]);
    }
}
