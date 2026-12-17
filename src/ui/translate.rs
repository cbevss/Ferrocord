//! The Translate plugin's window: which languages to translate between, and
//! whether to translate what you send.

use super::client::{Action, Client};
use super::net::Do;
use super::popups::{backdrop, dialog};
use super::servers::{choice, corner_close};
use super::widgets::*;
use crate::settings::PluginOptions;
use crate::theme::p;
use eframe::egui::{self, RichText};

/// Languages Google Translate takes: code and name.
pub const LANGS: &[(&str, &str)] = &[
    ("af", "Afrikaans"),
    ("ar", "Arabic"),
    ("bn", "Bengali"),
    ("bg", "Bulgarian"),
    ("ca", "Catalan"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("hr", "Croatian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("et", "Estonian"),
    ("tl", "Filipino"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("lv", "Latvian"),
    ("lt", "Lithuanian"),
    ("ms", "Malay"),
    ("no", "Norwegian"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sr", "Serbian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("es", "Spanish"),
    ("sw", "Swahili"),
    ("sv", "Swedish"),
    ("ta", "Tamil"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("vi", "Vietnamese"),
];

/// "es" is "Spanish"; a code that isn't in the list is shown as it is.
pub fn lang_name(code: &str) -> &str {
    if code == "auto" {
        return "Detect language";
    }
    LANGS.iter().find(|l| l.0.eq_ignore_ascii_case(code)).map_or(code, |l| l.1)
}

/// Position in the list a window's dropdown shows; `with_auto` puts "Detect language" first.
fn index_of(code: &str, with_auto: bool) -> usize {
    let at = LANGS.iter().position(|l| l.0.eq_ignore_ascii_case(code));
    match (with_auto, at) {
        (true, Some(i)) => i + 1,
        (true, None) => 0,
        (false, Some(i)) => i,
        // English, if a saved code isn't one we list.
        (false, None) => LANGS.iter().position(|l| l.0 == "en").unwrap_or(0),
    }
}

fn code_at(index: usize, with_auto: bool) -> &'static str {
    match (with_auto, index) {
        (true, 0) => "auto",
        (true, i) => LANGS.get(i - 1).map_or("auto", |l| l.0),
        (false, i) => LANGS.get(i).map_or("en", |l| l.0),
    }
}

pub struct TranslateSettings {
    received_from: usize,
    received_to: usize,
    sent_from: usize,
    sent_to: usize,
    auto: bool,
}

impl TranslateSettings {
    pub fn of(o: &PluginOptions) -> Self {
        TranslateSettings {
            received_from: index_of(&o.translate_source, true),
            received_to: index_of(&o.translate_target, false),
            sent_from: index_of(&o.translate_sent_source, true),
            sent_to: index_of(&o.translate_sent_target, false),
            auto: o.translate_auto,
        }
    }
}

pub fn window(ctx: &egui::Context, _c: &Client, w: &mut TranslateSettings, acts: &mut Vec<Action>) -> bool {
    let mut close = backdrop(ctx);
    let pal = p();
    let width = 440.0;
    let with_auto: Vec<(usize, &str)> = std::iter::once((0, "Detect language")).chain(LANGS.iter().enumerate().map(|(i, l)| (i + 1, l.1))).collect();
    let plain: Vec<(usize, &str)> = LANGS.iter().enumerate().map(|(i, l)| (i, l.1)).collect();
    dialog(ctx, "translate", width, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        close |= corner_close(ui, width);
        ui.label(RichText::new("Translate").font(fh(20.0)).color(pal.header));
        ui.add_space(16.0);
        ui.label(RichText::new("MESSAGES YOU RECEIVE").font(fh(12.0)).color(pal.secondary));
        ui.add_space(8.0);
        form_label(ui, "From", false);
        choice(ui, "tr-rf", &mut w.received_from, &with_auto, width);
        ui.add_space(12.0);
        form_label(ui, "To", false);
        choice(ui, "tr-rt", &mut w.received_to, &plain, width);
        ui.add_space(20.0);
        ui.label(RichText::new("MESSAGES YOU SEND").font(fh(12.0)).color(pal.secondary));
        ui.add_space(8.0);
        form_label(ui, "From", false);
        choice(ui, "tr-sf", &mut w.sent_from, &with_auto, width);
        ui.add_space(12.0);
        form_label(ui, "To", false);
        choice(ui, "tr-st", &mut w.sent_to, &plain, width);
        ui.add_space(20.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(width - 60.0);
                ui.label(RichText::new("Auto Translate").font(fm(16.0)).color(pal.header));
                ui.add(egui::Label::new(RichText::new("Translate your messages before they are sent. Each message you send goes to Google Translate first.").font(f(13.0)).color(pal.secondary)).wrap());
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switch(ui, &mut w.auto));
        });
        ui.add_space(24.0);
        match button_row(ui, width, &[("Cancel", pal.input), ("Save", pal.accent)]) {
            Some(0) => close = true,
            Some(_) => {
                acts.push(Action::Do(Do::TranslatePrefs {
                    source: code_at(w.received_from, true).to_owned(),
                    target: code_at(w.received_to, false).to_owned(),
                    sent_source: code_at(w.sent_from, true).to_owned(),
                    sent_target: code_at(w.sent_to, false).to_owned(),
                    auto: w.auto,
                }));
                close = true;
            }
            None => {}
        }
    });
    close
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_have_names() {
        assert_eq!(lang_name("es"), "Spanish");
        assert_eq!(lang_name("ZH-cn"), "Chinese (Simplified)");
        assert_eq!(lang_name("auto"), "Detect language");
        assert_eq!(lang_name("xx"), "xx");
    }

    #[test]
    fn dropdown_positions_go_back_to_the_same_code() {
        for (code, _) in LANGS {
            assert_eq!(code_at(index_of(code, true), true), *code);
            assert_eq!(code_at(index_of(code, false), false), *code);
        }
        assert_eq!(code_at(index_of("auto", true), true), "auto");
        assert_eq!(code_at(index_of("nonsense", false), false), "en");
    }
}
