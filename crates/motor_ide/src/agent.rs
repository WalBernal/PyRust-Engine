//! Lo que cambia un agente de IA (con `motor mcp`) visto desde el IDE: aviso
//! en la consola en cuanto pasa y una ventana con el historial para abrir o
//! deshacer cada cambio.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use eframe::egui::{self, Align, Layout, RichText};

use crate::icons::{self, ButtonStyle, Icon};
use crate::journal::{self, Change};
use crate::theme;

/// Qué pidió la persona en la ventana.
pub enum AgentAction {
    /// Abrir el archivo de un cambio.
    Open(String),
    /// Deshacer un cambio.
    Undo(u64),
}

/// Vigila el registro de cambios del proyecto.
#[derive(Default)]
pub struct AgentWatch {
    stamp: Option<SystemTime>,
    started: bool,
    /// Último cambio ya anunciado.
    seen: u64,
    /// Primer cambio hecho con el IDE abierto.
    first_live: Option<u64>,
    changes: Vec<Change>,
    /// ¿Está abierta la ventana del historial?
    pub open: bool,
}

fn ago(time: u64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let s = now.saturating_sub(time);
    match s {
        0..60 => "ahora".to_owned(),
        60..3600 => format!("hace {} min", s / 60),
        3600..86400 => format!("hace {} h", s / 3600),
        _ => format!("hace {} días", s / 86400),
    }
}

impl AgentWatch {
    /// Relee el registro si cambió y devuelve los cambios nuevos (los que ya
    /// había al abrir el proyecto no se anuncian).
    pub fn poll(&mut self, root: &Path) -> Vec<Change> {
        let stamp = journal::stamp(root);
        if self.started && stamp == self.stamp {
            return Vec::new();
        }
        self.stamp = stamp;
        self.changes = journal::list(root);
        let last = self.changes.last().map_or(0, |c| c.id);
        if !self.started {
            self.started = true;
            self.seen = last;
            return Vec::new();
        }
        let new: Vec<Change> = self
            .changes
            .iter()
            .filter(|c| c.id > self.seen && !c.undone)
            .cloned()
            .collect();
        if let Some(first) = new.first()
            && self.first_live.is_none()
        {
            self.first_live = Some(first.id);
        }
        self.seen = self.seen.max(last);
        new
    }

    /// ¿Hay algo que enseñar?
    pub fn has_history(&self) -> bool {
        !self.changes.is_empty()
    }

    /// Cambios hechos con el IDE abierto que siguen sin deshacer.
    pub fn live_count(&self) -> usize {
        self.first_live.map_or(0, |first| {
            self.changes
                .iter()
                .filter(|c| c.id >= first && !c.undone)
                .count()
        })
    }

    /// Botón de la barra de estado (abre o cierra la ventana).
    pub fn status_button(&mut self, ui: &mut egui::Ui) {
        if !self.has_history() {
            return;
        }
        let live = self.live_count();
        let label = if live > 0 {
            format!("Agente: {live} cambio(s)")
        } else {
            "Cambios del agente".to_owned()
        };
        let style = if live > 0 {
            ButtonStyle::Primary(theme::accent())
        } else {
            ButtonStyle::Flat
        };
        if icons::button(ui, Icon::Sparkle, &label, style)
            .on_hover_text("Lo que ha cambiado un asistente de IA (motor mcp): abrir o deshacer")
            .clicked()
        {
            self.open = !self.open;
        }
    }

    /// Ventana con el historial.
    pub fn window(&mut self, ctx: &egui::Context, dirty: &[String]) -> Option<AgentAction> {
        let mut action = None;
        let mut open = self.open;
        egui::Window::new("Cambios del agente")
            .open(&mut open)
            .default_width(520.0)
            .default_height(360.0)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Un asistente de IA conectado con «motor mcp» hizo estos cambios. \
                         «Deshacer» deja el archivo como estaba antes del cambio \
                         (también se deshacen los cambios posteriores del agente a ese archivo).",
                    )
                    .small()
                    .color(theme::dim()),
                );
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for c in self.changes.iter().rev().take(40) {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("#{}", c.id))
                                    .small()
                                    .color(theme::dim()),
                            );
                            ui.label(RichText::new(ago(c.time)).small().color(theme::dim()));
                            if ui.link(&c.file).on_hover_text("Abrir el archivo").clicked() {
                                action = Some(AgentAction::Open(c.file.clone()));
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if c.undone {
                                    ui.label(RichText::new("deshecho").small().color(theme::dim()));
                                } else if icons::button(
                                    ui,
                                    Icon::Undo,
                                    "Deshacer",
                                    ButtonStyle::Normal,
                                )
                                .on_hover_text(if dirty.contains(&c.file) {
                                    "Ojo: tienes cambios sin guardar en este archivo"
                                } else {
                                    "Volver a como estaba antes de este cambio"
                                })
                                .clicked()
                                {
                                    action = Some(AgentAction::Undo(c.id));
                                }
                            });
                        });
                        let color = if c.undone {
                            theme::dim()
                        } else {
                            theme::text()
                        };
                        ui.label(RichText::new(&c.summary).color(color));
                        ui.add_space(4.0);
                    }
                });
            });
        self.open = open;
        action
    }
}
