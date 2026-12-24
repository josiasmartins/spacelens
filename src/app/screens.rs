//! Welcome, progress and overview screens.

use super::*;

impl App {
    pub(super) fn welcome(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.16);
            ui.label(RichText::new("Descubra o que está ocupando seu espaço").size(32.0).strong());
            ui.add_space(4.0);
            ui.label(RichText::new("Maiores arquivos e pastas, duplicados e arquivos esquecidos — em segundos.").color(MUTED).size(16.0));
            ui.add_space(26.0);
            if ui.add_sized([230.0, 46.0], primary("Escolher pasta…")).clicked() {
                self.pick_folder(ctx);
            }
            ui.add_space(10.0);
            if ui.add_sized([230.0, 40.0], egui::Button::new(RichText::new("Analisar todas as unidades").strong()).stroke(Stroke::new(1.0, ACCENT))).clicked() {
                let all = self.drives.clone();
                self.start(ctx, all);
            }
            ui.add_space(22.0);
            ui.label(RichText::new("ou analise um disco específico").color(MUTED));
            ui.add_space(8.0);
            let drives = self.drives.clone();
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - drives.len() as f32 * 96.0).max(0.0) / 2.0);
                for d in drives {
                    if ui.add_sized([86.0, 50.0], egui::Button::new(RichText::new(d.display().to_string()).strong().size(16.0))).clicked() {
                        self.start(ctx, vec![d]);
                    }
                }
            });
        });
    }

    pub(super) fn progress_screen(&mut self, ui: &mut Ui) {
        ui.add_space(ui.available_height() * 0.25);
        ui.vertical_centered(|ui| {
            ui.add(egui::Spinner::new().size(42.0).color(ACCENT));
            ui.add_space(14.0);
            ui.label(RichText::new("Analisando…").size(26.0).strong());
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} arquivos · {}", num(self.prog.files.load(Relaxed)), human(self.prog.bytes.load(Relaxed)))).size(18.0).color(ACCENT2));
        });
    }

    pub(super) fn content(&mut self, ui: &mut Ui) {
        match self.view {
            View::Overview => self.overview(ui),
            View::Largest | View::Old => self.file_list(ui),
            View::Folders => self.folders(ui),
            View::Dupes => self.dupes_view(ui),
            View::Cleanup => self.cleanup_view(ui),
        }
    }

    pub(super) fn overview(&mut self, ui: &mut Ui) {
        let d = self.data.as_ref().unwrap();
        let wasted: u64 = self.dupes.iter().map(|g| g.wasted()).sum();
        let mut cats = [(0u64, 0u64); 8];
        for e in &d.exts {
            let c = &mut cats[category(&e.ext)];
            c.0 += e.size;
            c.1 += e.count;
        }
        let big: Vec<&FileEntry> = d.files.iter().take_while(|f| f.size >= 1 << 30).collect();
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.columns(4, |c| {
                stat(&mut c[0], "Espaço usado", human(d.total_size), ACCENT2);
                stat(&mut c[1], "Arquivos", num(d.files.len() as u64), TEXT);
                stat(&mut c[2], "Pastas", num(d.dir_count), TEXT);
                let dup = if self.dupes_ready { human(wasted) } else { "calculando…".into() };
                stat(&mut c[3], "Desperdício em duplicados", dup, if wasted > 0 { DANGER } else { OK });
            });
            ui.add_space(6.0);
            card(ui, |ui| {
                ui.label(RichText::new("Por tipo de arquivo").strong().size(16.0));
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                let total = d.total_size.max(1) as f32;
                let mut x = rect.left();
                let mut order: Vec<usize> = (0..8).collect();
                order.sort_by_key(|&i| std::cmp::Reverse(cats[i].0));
                for &i in &order {
                    let w = rect.width() * cats[i].0 as f32 / total;
                    if w >= 1.0 {
                        ui.painter().rect_filled(Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w - 1.5, 18.0)), 4, CATEGORY_COLORS[i]);
                    }
                    x += w;
                }
                ui.add_space(10.0);
                for &i in &order {
                    if cats[i].1 == 0 {
                        continue;
                    }
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), Sense::hover());
                        ui.painter().rect_filled(r, 4, CATEGORY_COLORS[i]);
                        cell(ui, 110.0, RichText::new(CATEGORY_NAMES[i]));
                        cell(ui, 80.0, RichText::new(human(cats[i].0)).strong());
                        ui.label(RichText::new(format!("{:.1}%  ·  {} arquivos", cats[i].0 as f32 * 100.0 / total, num(cats[i].1))).color(MUTED));
                    });
                }
            });
            ui.add_space(6.0);
            ui.columns(2, |c| {
                card(&mut c[0], |ui| {
                    ui.set_min_height(260.0);
                    ui.label(RichText::new("Extensões que mais pesam").strong().size(16.0));
                    ui.add_space(6.0);
                    let max = d.exts.first().map(|e| e.size).unwrap_or(1).max(1) as f32;
                    for e in d.exts.iter().take(9) {
                        ui.horizontal(|ui| {
                            let name = if e.ext.is_empty() { "(sem extensão)".to_string() } else { format!(".{}", e.ext) };
                            cell(ui, 100.0, RichText::new(name).strong());
                            cell(ui, 72.0, RichText::new(human(e.size)).color(ACCENT2));
                            bar(ui, e.size as f32 / max, CATEGORY_COLORS[category(&e.ext)], 8.0);
                        });
                    }
                });
                card(&mut c[1], |ui| {
                    ui.set_min_height(260.0);
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("Sugestões").strong().size(16.0));
                    ui.add_space(8.0);
                    if self.dupes_ready && wasted > 0 {
                        ui.label(RichText::new(format!("• {} podem ser liberados removendo {} grupos de duplicados.", human(wasted), num(self.dupes.len() as u64))).color(TEXT));
                    } else if !self.dupes_ready {
                        ui.label(RichText::new("• Procurando duplicados em segundo plano…").color(MUTED));
                    }
                    if !big.is_empty() {
                        let s: u64 = big.iter().map(|f| f.size).sum();
                        ui.label(format!("• {} arquivo(s) acima de 1 GB ocupam {}.", big.len(), human(s)));
                    }
                    if let Some(f) = d.files.first() {
                        ui.label(format!("• O maior arquivo é {} ({}).", file_name(f), human(f.size)));
                    }
                    if let Some(f) = d.folders.first() {
                        ui.label(format!("• A pasta mais pesada é {} ({}).", f.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), human(f.size)));
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Análise em {:.1}s · {} itens sem permissão de leitura", d.elapsed.as_secs_f32(), num(d.errors))).color(MUTED).size(12.0));
                });
            });
        });
    }
}
