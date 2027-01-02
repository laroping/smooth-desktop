use crate::{app::*, data::*, ui::*};
use super::{SettingId, setting_on, setting_text};

/// Where the three themes are to choose from, in the card `r`: painted and clicked by the same measure.
pub fn theme_choice(r: R, scale: f64) -> R {
    let px = |v: f64| (v * scale).round() as i32;
    let (mid, h) = ((r.t + r.b) / 2, px(34.0));
    R::new(r.r - px(11.0) - px(216.0), mid - h / 2, r.r - px(11.0), mid - h / 2 + h)
}

/// Where a message shows. All of it is painted at once: the glass needs what is behind it.
pub fn toast_area(scale: f64, client: R) -> R {
    R::new(client.l, client.b - (84.0 * scale).round() as i32, client.r, client.b)
}

/// From the last setting to the first card of "What's slow", with its heading.
pub const HINTS_TOP: f64 = 50.0;
pub fn hint_h(g: &G, text: &str, w: i32) -> i32 {
    g.wrap_h(text, Font::Ui, w - g.px(32.0)) + g.px(30.0)
}

impl App {
    // ---------------- «Параметры» ----------------
    pub fn draw_settings(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        g.clip(lay.body);
        // the cards, switches and choices of the bar's own settings
        let ink = if th.dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) };
        let on_accent = if th.dark { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) };
        // one card for all of them, with a line between two; the highlight glides from one to the next
        let card = th.bg.lerp(ink, 0.05);
        let line = |x: R, y: i32| g.hline(x.l + g.px(16.0), x.r - g.px(16.0), y, card.lerp(ink, 0.07));
        let over = lay.setting_cards.iter().enumerate().find(|(i, c)| c.1 != SettingId::Theme && ui.hit == Hit::Setting(*i)).map(|(_, c)| c.0);
        if let (Some(a), Some(b)) = (lay.setting_cards.first().map(|c| c.0), lay.setting_cards.last().map(|c| c.0)) {
            let all = R::new(a.l, a.t, a.r, b.b);
            g.soft(all, g.px(14.0), card);
            lay.setting_cards.iter().skip(1).for_each(|c| line(c.0, c.0.t));
            // counted from the top of the card, so that it stays with it when the page is scrolled
            if let Some((top, lit)) = motion::follow("settings", over.map(|r| (r.t - a.t) as f32), all) {
                let top = a.t as f32 + top + g.px(4.0) as f32;
                g.soft_at(R::new(a.l + g.px(4.0), 0, a.r - g.px(4.0), 0), top, top + (a.h() - g.px(8.0)) as f32, g.px(11.0), card.lerp(ink, 0.045 * lit));
            }
        }
        for (i, (r, id)) in lay.setting_cards.iter().enumerate() {
            let track = card.lerp(ink, 0.12);
            let (title, mut desc) = setting_text(*id);
            let fixed = *id == SettingId::Theme && crate::ui::theme_fixed();
            if fixed { desc = crate::ui::theme_fixed_note().into(); }
            let pad = g.px(16.0);
            let mid = (r.t + r.b) / 2;
            let right; // where the words end
            match id {
                SettingId::Theme => {
                    let box_ = theme_choice(*r, g.s);
                    right = box_.l;
                    let seg = [t!("Светлая", "Light", ar: "فاتح", ja: "ライト", pt: "Claro", zh: "浅色", es: "Claro", de: "Hell", fr: "Clair", tr: "Açık", tw: "淺色", uk: "Світла", pl: "Jasny"), t!("Тёмная", "Dark", ar: "داكن", ja: "ダーク", pt: "Escuro", zh: "深色", es: "Oscuro", de: "Dunkel", fr: "Sombre", tr: "Koyu", tw: "深色", uk: "Темна", pl: "Ciemny"), t!("Системная", "System", ar: "النظام", ja: "システム", pt: "Sistema", zh: "系统", es: "Sistema", fr: "Système", tr: "Sistem", tw: "系統", uk: "Системна", de: "System", pl: "Systemowy")];
                    g.soft(box_, g.px(12.0), if th.dark { th.bg.lerp(Rgb(0, 0, 0), 0.35) } else { card.lerp(ink, 0.05) });
                    let inner = box_.inset(g.px(3.0));
                    let cell = |i: f32| {
                        let l = inner.l + (inner.w() as f32 * i / 3.0).round() as i32;
                        R::new(l, inner.t, l + inner.w() / 3, inner.b)
                    };
                    if !fixed {
                        let at = motion::glide("theme", d.cfg.theme as f32, *r);
                        g.soft(cell(at), g.px(9.5), if th.dark { card.lerp(ink, 0.13) } else { Rgb(255, 255, 255) });
                    }
                    for (i, s) in seg.iter().enumerate() {
                        let on = !fixed && d.cfg.theme as usize == i;
                        g.text_center(cell(i as f32).inset(g.px(2.0)), s, Font::Small, if on { th.text } else { th.dim });
                    }
                }
                _ => {
                    let on = setting_on(*id, d);
                    let enabled = !(*id == SettingId::Etw && !d.is_admin);
                    let (w, h) = (g.px(42.0), g.px(24.0));
                    let t = R::new(r.r - pad - w, mid - h / 2, r.r - pad, mid - h / 2 + h);
                    let go = motion::glide(("switch", i), on as u8 as f32, *r);
                    g.soft(t, h / 2, track.lerp(th.accent, go));
                    let gap = (h - g.px(17.0)) / 2;
                    let k = h - 2 * gap;
                    let x = t.l + gap + ((t.w() - 2 * gap - k) as f32 * go).round() as i32;
                    g.soft(R::new(x, t.t + gap, x + k, t.t + gap + k), k, th.dim.lerp(on_accent, go));
                    right = if enabled { t.l } else {
                        let note = t!("нужен администратор", "administrator needed", ar: "يلزم المسؤول", ja: "管理者権限が必要です", pt: "requer administrador", zh: "需要管理员权限", es: "se necesita administrador", de: "Administrator erforderlich", fr: "droits d’administrateur requis", tr: "yönetici izni gerekiyor", tw: "需要系統管理員權限", uk: "потрібен адміністратор", pl: "wymagany administrator");
                        let l = t.l - g.px(12.0) - g.text_w(note, Font::Small);
                        g.text_right(R::new(l - 1, r.t, t.l - g.px(12.0), r.b), note, Font::Small, th.dim);
                        l
                    };
                }
            }
            let words = |t: f64, b: f64| R::new(r.l + pad, r.t + g.px(t), right - g.px(14.0), r.t + g.px(b));
            g.text(words(11.0, 30.0), title, Font::Ui, th.text);
            g.text(words(31.0, 49.0), &desc, Font::Small, th.dim);
        }
        if let Some(last) = lay.setting_cards.last().map(|c| c.0) {
            let title = t!("Что тормозит", "What's slow", ar: "ما البطيء", ja: "遅い原因", pt: "O que está lento", zh: "什么在变慢", es: "Qué va lento", de: "Was bremst", fr: "Ce qui ralentit", tr: "Ne yavaşlatıyor?", tw: "變慢原因", uk: "Що гальмує", pl: "Co spowalnia");
            g.text(R::new(last.l + g.px(4.0), last.b + g.px(20.0), last.r, last.b + g.px(44.0)), title, Font::Small, th.dim);
            let top = last.b + g.px(HINTS_TOP);
            let hints: Vec<(String, i32)> = d.hints().into_iter().map(|h| (hint_h(g, &h, last.w()), h)).map(|(tall, h)| (h, tall)).collect();
            let mut y = top;
            g.soft(R::new(last.l, top, last.r, top + hints.iter().map(|h| h.1).sum::<i32>()), g.px(14.0), card);
            for (h, tall) in hints {
                let r = R::new(last.l, y, last.r, y + tall);
                if y > top { line(r, y); }
                g.text_wrapped(R::new(r.l + g.px(16.0), r.t + g.px(15.0), r.r - g.px(16.0), r.b - g.px(15.0)), &h, Font::Ui, th.text);
                y = r.b;
            }
            super::draw_vbar(g, lay.body, (y - lay.body.t) as f64 + g.px(20.0) as f64 + ui.scroll, ui.scroll, false);
        }
        g.unclip();
    }

    // ---------------- «Производительность» ----------------

    pub fn draw_run_dialog(&self, g: &G, ui: &Ui, lay: &Lay) {
        let much = motion::glow("run", ui.run, lay.body);
        let mut kept = self.run_glass.borrow_mut();
        if much <= 0.0 {
            *kept = Vec::new();
            return;
        }
        let th = g.th;
        let ink = if th.dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) };
        // what shines through stays as it was when the box came: the list under it is painted anew in parts
        if kept.len() != (lay.run_panel.w() * lay.run_panel.h()).max(0) as usize {
            *kept = g.behind(lay.run_panel);
        }
        g.veil(lay.body, Rgb(0, 0, 0), much * if th.dark { 0.45 } else { 0.18 });
        // it comes up a little, and its field with it (place_run_input)
        let down = (g.px(12.0) as f32 * (1.0 - much)).round() as i32;
        self.run_down.set((down, much));
        let drop = |r: R| R::new(r.l, r.t + down, r.r, r.b + down);
        let p = drop(lay.run_panel);
        g.coming(p.inset(-g.px(2.0)), much, || {
            g.glass_over(p, g.px(20.0), th.bg, 0.92, th.bg.lerp(ink, 0.13), Some(&kept));
            let line = |t: f64, b: f64| R::new(p.l + g.px(22.0), p.t + g.px(t), p.r - g.px(22.0), p.t + g.px(b));
            g.text(line(18.0, 40.0), t!("Запустить новую задачу", "Run new task", ar: "تشغيل مهمة جديدة", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务", es: "Ejecutar nueva tarea", de: "Neuen Task ausführen", fr: "Exécuter une nouvelle tâche", tr: "Yeni görev çalıştır", tw: "執行新工作", uk: "Запустити нове завдання", pl: "Uruchom nowe zadanie"), Font::Semibold, th.text);
            g.text(line(41.0, 59.0), t!("Имя программы, папки, документа или веб-адреса", "A program, folder, document or web address", ar: "برنامج أو مجلد أو مستند أو عنوان ويب", ja: "プログラム、フォルダー、ドキュメント、または Web アドレス", pt: "Um programa, pasta, documento ou endereço web", zh: "程序、文件夹、文档或网址", es: "Un programa, carpeta, documento o dirección web", tw: "程式、資料夾、檔案或網址", uk: "Ім'я програми, теки, документа або вебадреси", fr: "Un programme, un dossier, un document ou une adresse web", de: "Ein Programm, Ordner, Dokument oder eine Webadresse", tr: "Program, klasör, belge veya web adresi", pl: "Program, folder, dokument lub adres internetowy"), Font::Small, th.dim);
            g.soft(drop(lay.run_input), g.px(12.0), th.panel);
            g.ice(drop(lay.run_input), g.px(12.0), 0.25);
        let buttons = [
            (lay.run_ok, t!("ОК", "OK", ar: "موافق", ja: "OK", pt: "OK", zh: "确定", es: "Aceptar", tw: "確定", uk: "ОК", de: "In Ordnung", pl: "OK"), Hit::RunOk, true),
            (lay.run_cancel, t!("Отмена", "Cancel", ar: "إلغاء", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", uk: "Скасувати", pl: "Anuluj"), Hit::RunCancel, false),
            (lay.run_browse, t!("Обзор…", "Browse…", ar: "استعراض…", ja: "参照…", pt: "Procurar…", zh: "浏览…", es: "Examinar…", tw: "瀏覽…", uk: "Огляд…", fr: "Parcourir…", de: "Durchsuchen…", tr: "Gözat…", pl: "Przeglądaj…"), Hit::RunBrowse, false),
        ];
        for (i, (r, label, hit, primary)) in buttons.into_iter().enumerate() {
            let lit = motion::glow(("run button", i), ui.run && ui.hit == hit, lay.run_panel);
            let iced = winrust_common::ice::on();
            let ground = if iced { th.bg.lerp(ink, if primary { 0.15 } else { 0.08 } + 0.06 * lit) } else if primary { th.accent.lerp(ink, 0.16 * lit) } else { th.bg.lerp(ink, 0.09 + 0.06 * lit) };
            let radius = g.px(if iced { 18.0 } else { 12.0 });
            g.soft(drop(r), radius, ground);
            g.ice(drop(r), radius, if primary { 0.75 } else { 0.5 } + 0.2 * lit);
            g.text_center(drop(r), label, Font::Ui, if primary && !iced { if th.dark { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) } } else { th.text });
        }
        });
    }

    pub fn draw_overlay(&self, g: &G, ui: &Ui, client: R) {
        let th = g.th;
        if let Some((text, (mx, my))) = &ui.tip {
            let (side, over) = (g.px(12.0), g.px(8.0));
            let wide = g.text_w(text, Font::Small);
            let one = wide <= g.px(406.0) && !text.contains('\n');
            let w = if one { wide } else { g.px(406.0) } + 2 * side;
            let h = g.wrap_h(text, Font::Small, if one { w } else { w - 2 * side }) + 2 * over;
            let mut x = mx + g.px(14.0);
            let mut y = my + g.px(20.0);
            if x + w > client.r {
                x = client.r - w - g.px(6.0);
            }
            if y + h > client.b {
                y = my - h - g.px(8.0);
            }
            let r = R::new(x, y, x + w, y + h);
            let ink = if th.dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) };
            g.glass(r, g.px(9.0), th.panel, if winrust_common::ice::on() { f32::from(winrust_common::frost::tinted(150)) / 255.0 } else { 1.0 }, th.bg.lerp(ink, 0.16));
            // one line stands in the middle, with as much room on every side; capitals sit below the middle of their line
            if one { g.text_center(R::new(r.l, r.t - g.px(1.0), r.r, r.b - g.px(1.0)), text, Font::Small, th.text) } else { g.text_wrapped(R::new(r.l + side, r.t + over, r.r - side, r.b - over), text, Font::Small, th.text) }
        }
        if let Some((msg, _)) = &ui.toast {
            let tw = g.text_w(msg, Font::Ui).min(client.w() - g.px(160.0)) + g.px(40.0);
            let r = R::new(client.l + (client.w() - tw) / 2 + g.px(20.0), client.b - g.px(60.0), client.l + (client.w() + tw) / 2 + g.px(20.0), client.b - g.px(20.0));
            let up = motion::glow(("message", msg), true, toast_area(g.s, client));
            let down = (g.px(24.0) as f32 * (1.0 - up)) as i32;
            let r = R::new(r.l, r.t + down, r.r, r.b + down);
            // the glass of the bar, as dark as that is set
            let ink = if th.dark { Rgb(255, 255, 255) } else { Rgb(0, 0, 0) };
            let tint = winrust_common::home::look().map_or(0.72, |l| if l.glass { l.tint.clamp(0.5, 0.92) } else { 1.0 });
            g.coming(r.inset(-g.px(2.0)), up, || {
                g.glass(r, g.px(11.0), th.bg, tint, th.bg.lerp(ink, 0.16));
                g.text_center(r.inset(g.px(8.0)), msg, Font::Ui, th.text);
            });
        }
    }
}

