//! Sign-in screen: email + password (with 2FA), or an account token.

use super::icons;
use super::widgets::*;
use crate::backend::{self, LoginResult, MfaChallenge};
use crate::theme::p;
use eframe::egui::{self, Color32, Key, Rect, RichText, Sense, Ui, Vec2, vec2};
use std::sync::mpsc::Receiver;

#[derive(Default, PartialEq)]
enum Mode {
    #[default]
    Email,
    Mfa(MfaChallenge),
    Token,
}

#[derive(Default)]
pub struct LoginForm {
    mode: Mode,
    email: String,
    password: String,
    code: String,
    token: String,
    pub remember: bool,
    pending: Option<Receiver<anyhow::Result<LoginResult>>>,
    /// The pending request is waiting on the Windows passkey prompt.
    passkey_busy: bool,
    /// Card height from the last frame, to keep it centred.
    card_h: f32,
    pub error: Option<String>,
}

impl LoginForm {
    pub fn with_error(err: Option<String>) -> Self {
        LoginForm { remember: true, error: err, ..Default::default() }
    }

    /// Demo only: the 2FA step for an account with a security key and an app.
    pub fn demo_mfa() -> Self {
        let mfa = MfaChallenge { ticket: "demo".into(), totp: true, backup: true, webauthn: Some("{}".into()), ..Default::default() };
        LoginForm { mode: Mode::Mfa(mfa), ..Self::with_error(None) }
    }

    /// Returns (token, remember) once signed in.
    pub fn show(&mut self, ui: &mut Ui, rect: Rect) -> Option<(String, bool)> {
        let pal = p();
        let mut done = None;
        if let Some(rx) = &self.pending {
            if let Ok(result) = rx.try_recv() {
                self.pending = None;
                self.passkey_busy = false;
                match result {
                    Ok(LoginResult::Token(t)) => done = Some((t, self.remember)),
                    Ok(LoginResult::NeedsMfa(mfa)) => {
                        self.mode = Mode::Mfa(mfa);
                        self.error = None;
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
        }
        if done.is_some() {
            self.password.clear();
            return done;
        }
        let ctx = ui.ctx().clone();

        // Background: soft diagonal bands in the accent colour.
        ui.painter().rect_filled(rect, 0.0, pal.rail);
        for i in 0..6 {
            let t = i as f32 / 6.0;
            let c = pal.accent.gamma_multiply(0.05 + t * 0.03);
            let y = rect.top() + rect.height() * t;
            let pts = vec![
                egui::pos2(rect.left(), y),
                egui::pos2(rect.right(), y - rect.height() * 0.35),
                egui::pos2(rect.right(), y - rect.height() * 0.30),
                egui::pos2(rect.left(), y + rect.height() * 0.05),
            ];
            ui.painter().add(egui::Shape::convex_polygon(pts, c, egui::Stroke::NONE));
        }

        let card_h = if self.card_h > 0.0 { self.card_h } else { 470.0 };
        let card = Rect::from_center_size(rect.center(), vec2(480.0, card_h));
        let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(card));
        let resp_card = egui::Frame::new()
            .fill(pal.chat)
            .corner_radius(8)
            .shadow(egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(80) })
            .inner_margin(egui::Margin::same(32))
            .show(&mut cui, |ui| {
                let mut passkey_clicked = false;
                ui.set_width(416.0);
                ui.vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                    icons::logo_tile(ui.painter(), r, 18.0, pal.accent, Color32::WHITE);
                    ui.add_space(8.0);
                    let (head, sub) = match &self.mode {
                        Mode::Email => ("Welcome back!", "Sign in with your Discord account"),
                        Mode::Mfa(m) if m.webauthn.is_some() && !(m.totp || m.backup) => ("Multi-Factor Authentication", "Confirm it's you with your security key or passkey"),
                        Mode::Mfa(m) if m.webauthn.is_some() => ("Multi-Factor Authentication", "Use your security key, or enter a code"),
                        Mode::Mfa(_) => ("Multi-Factor Authentication", "Enter the code from your authenticator app"),
                        Mode::Token => ("Sign in with a token", "Paste your own Discord account token"),
                    };
                    ui.label(RichText::new(head).font(fh(24.0)).color(pal.header));
                    ui.label(RichText::new(sub).font(f(16.0)).color(pal.secondary));
                });
                ui.add_space(20.0);
                let busy = self.pending.is_some();
                let mut submit = false;
                let field = |ui: &mut Ui, label: &str, text: &mut String, password: bool| -> egui::Response {
                    ui.label(RichText::new(label).font(fh(12.0)).color(pal.secondary));
                    ui.add_space(4.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(text)
                            .password(password)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::same(10))
                            .font(f(16.0))
                            .background_color(pal.rail),
                    );
                    ui.add_space(14.0);
                    r
                };
                match &self.mode {
                    Mode::Email => {
                        let r1 = field(ui, "EMAIL OR PHONE NUMBER *", &mut self.email, false);
                        let r2 = field(ui, "PASSWORD *", &mut self.password, true);
                        submit |= (r1.lost_focus() || r2.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter));
                    }
                    Mode::Mfa(m) => {
                        let (has_key, has_code) = (m.webauthn.is_some(), m.totp || m.backup);
                        if has_key {
                            passkey_clicked |= passkey_button(ui, "Use security key or passkey", busy, self.passkey_busy, true);
                            if has_code {
                                or_divider(ui);
                            }
                        }
                        if has_code {
                            let r = field(ui, "6-DIGIT CODE OR 8-CHARACTER BACKUP CODE *", &mut self.code, false);
                            if !has_key {
                                r.request_focus();
                            }
                            submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        }
                    }
                    Mode::Token => {
                        let r = field(ui, "TOKEN *", &mut self.token, true);
                        submit |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        ui.label(RichText::new("Never paste a token someone else gave you — it would sign you into their account, or theirs into yours.").font(f(13.0)).color(pal.muted));
                        ui.add_space(8.0);
                    }
                }
                check(ui, &mut self.remember, "Stay signed in on this computer");
                if let Some(err) = &self.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).color(pal.red));
                }
                ui.add_space(14.0);
                let key_only = matches!(&self.mode, Mode::Mfa(m) if !(m.totp || m.backup));
                if !key_only {
                    let label = if busy && !self.passkey_busy { "Signing in…" } else { "Log In" };
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                    let fill = if busy { pal.accent.gamma_multiply(0.6) } else if resp.hovered() { pal.accent.gamma_multiply(0.85) } else { pal.accent };
                    ui.painter().rect_filled(r, 4.0, fill);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, label, fm(16.0), Color32::WHITE);
                    if resp.clicked() {
                        submit = true;
                    }
                }
                if self.mode == Mode::Email {
                    or_divider(ui);
                    passkey_clicked |= passkey_button(ui, "Sign in with a passkey", busy, self.passkey_busy, false);
                }
                if passkey_clicked && !busy {
                    self.error = None;
                    self.passkey_busy = true;
                    let hwnd = crate::passkey::foreground_window();
                    self.pending = Some(match &self.mode {
                        Mode::Mfa(m) => {
                            let m = m.clone();
                            backend::run_blocking(ctx.clone(), async move { backend::submit_mfa_webauthn(m, hwnd).await.map(LoginResult::Token) })
                        }
                        _ => backend::run_blocking(ctx.clone(), async move { backend::passkey_login(hwnd).await.map(LoginResult::Token) }),
                    });
                }
                if submit && !busy {
                    self.error = None;
                    match &self.mode {
                        Mode::Email => {
                            if self.email.trim().is_empty() || self.password.is_empty() {
                                self.error = Some("Enter your email and password.".into());
                            } else {
                                let (e, pw) = (self.email.trim().to_owned(), self.password.clone());
                                self.pending = Some(backend::run_blocking(ctx.clone(), backend::login(e, pw)));
                            }
                        }
                        Mode::Mfa(m) => {
                            let (m, code) = (m.clone(), self.code.trim().to_owned());
                            if code.is_empty() {
                                self.error = Some("Enter your code first.".into());
                            } else {
                                self.pending = Some(backend::run_blocking(ctx.clone(), async move { backend::submit_mfa(m, code).await.map(LoginResult::Token) }));
                            }
                        }
                        Mode::Token => {
                            let t = self.token.trim().trim_matches('"').to_owned();
                            if t.is_empty() {
                                self.error = Some("Paste a token first.".into());
                            } else {
                                done = Some((t, self.remember));
                            }
                        }
                    }
                }
                ui.add_space(10.0);
                let switch = match self.mode {
                    Mode::Email => "Sign in with a token instead",
                    _ => "Sign in with email instead",
                };
                if ui.link(RichText::new(switch).font(f(14.0)).color(pal.link)).clicked() && !busy {
                    self.mode = if self.mode == Mode::Email { Mode::Token } else { Mode::Email };
                    self.code.clear();
                    self.error = None;
                }
            });
        let h = resp_card.response.rect.height();
        if (h - self.card_h).abs() > 0.5 {
            self.card_h = h;
            ctx.request_repaint();
        }
        if done.is_some() {
            self.password.clear();
            self.token.clear();
        }
        done
    }
}

/// "──── OR ────" between two ways to sign in.
fn or_divider(ui: &mut Ui) {
    let pal = p();
    ui.add_space(12.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
    let y = r.center().y;
    ui.painter().hline(r.left()..=r.center().x - 22.0, y, egui::Stroke::new(1.0, pal.divider));
    ui.painter().hline(r.center().x + 22.0..=r.right(), y, egui::Stroke::new(1.0, pal.divider));
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, "OR", fh(12.0), pal.muted);
    ui.add_space(12.0);
}

/// Full-width button that opens the Windows passkey prompt.
fn passkey_button(ui: &mut Ui, label: &str, busy: bool, waiting: bool, primary: bool) -> bool {
    let pal = p();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
    let base = if primary { pal.accent } else { pal.grey };
    let fill = if busy { base.gamma_multiply(0.6) } else if resp.hovered() { base.gamma_multiply(0.85) } else { base };
    ui.painter().rect_filled(r, 4.0, fill);
    let text = if waiting { "Waiting for your passkey…" } else { label };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), fm(16.0), Color32::WHITE);
    let total = 20.0 + 8.0 + galley.size().x;
    let x0 = r.center().x - total / 2.0;
    icons::paint(ui.painter(), Rect::from_center_size(egui::pos2(x0 + 10.0, r.center().y), Vec2::splat(20.0)), icons::Icon::Shield, Color32::WHITE);
    ui.painter().galley(egui::pos2(x0 + 28.0, r.center().y - galley.size().y / 2.0), galley, Color32::WHITE);
    if !busy {
        resp.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    resp.clicked()
}
