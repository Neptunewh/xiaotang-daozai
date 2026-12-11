//! 从 Windows 任务栏移植到常驻胶囊上的快捷按钮（托盘隐藏图标、输入法、网络、音量）。
//! 鼠标悬停在这些按钮上时不自动展开岛仔，可直接在胶囊上点击或滚轮操作。

use crate::app::{App, Cmd, Env};
use crate::bar_layout as bar;
use crate::model::NetworkKind;
use crate::paint::{self, Card, H};
use crate::theme::{self, W};
use eframe::egui::{self, Color32, Rect, Vec2};

impl App {
    fn register_resident_interactive(&mut self, rect: Rect, vertical: bool) {
        if !rect.is_positive() {
            return;
        }
        let expanded = if vertical {
            rect.expand2(Vec2::new(14.0, 0.0))
        } else {
            rect.expand2(Vec2::new(0.0, 12.0))
        };
        self.resident_interactive_rects.push((self.dock(), expanded));
    }

    /// 绘制单个可交互任务栏移植按钮；在竖向侧边胶囊和横向胶囊中共享。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_taskbar_button(
        &mut self,
        c: &Card,
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        vertical: bool,
        slot: usize,
        env: &Env,
    ) {
        let hit_rect = c.rect(cx - w / 2.0, cy - h / 2.0, w, h).intersect(c.painter.clip_rect());
        self.register_resident_interactive(hit_rect, vertical);

        let response = c
            .hit(cx - w / 2.0, cy - h / 2.0, w, h, ("taskbar-btn", vertical, slot))
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let (hover, press) = c.hover_t(&response);
        if hover > 0.01 || press > 0.01 {
            c.fill(
                cx - w / 2.0 + 2.0,
                cy - h / 2.0 + 1.5,
                (w - 4.0).max(0.0),
                (h - 3.0).max(0.0),
                6.0,
                Color32::from_white_alpha((hover * 28.0 + press * 20.0) as u8),
            );
        }
        let ic = c.scaled(cx, cy, 1.0 - press * 0.08);

        match slot {
            bar::TRAY_OVERFLOW => {
                let color = paint::mix(theme::GRAY, theme::WHITE, 0.65 + 0.35 * hover);
                paint::chevron_up(&ic, cx, cy, color);
                if c.live && response.clicked() {
                    self.pending.push(Cmd::ToggleTrayOverflow);
                }
                let tip = crate::tr!(
                    "显示隐藏的图标\n点击弹出或收起系统托盘",
                    "Show hidden icons\nClick to toggle system tray"
                );
                crate::quota_ui::bar_tooltip(response, tip.into());
            }
            bar::IME => {
                let label = env.input.map(crate::input::State::short_label).unwrap_or("中");
                let full = env
                    .input
                    .map(crate::input::State::full_label)
                    .unwrap_or_else(|| crate::tr!("输入法", "Input method"));
                ic.centered_text(cx, cy, label, 11.5, W::Semibold, theme::WHITE, H::Center);
                if c.live {
                    if response.clicked() {
                        self.pending.push(Cmd::ToggleImeMode);
                    }
                    if response.secondary_clicked() {
                        self.pending.push(Cmd::SwitchInputMethod);
                    }
                }
                let tip = crate::tr!(
                    "输入法：{}\n左键切换中英文 · 右键切换输入法",
                    "Input method: {}\nLeft-click to toggle mode · Right-click to switch layout";
                    full
                );
                crate::quota_ui::bar_tooltip(response, tip);
            }
            bar::NETWORK => {
                let connected = env.network.unwrap_or(true);
                if !connected {
                    paint::network_off(&ic, cx, cy, theme::WHITE);
                } else if env.network_kind == NetworkKind::Ethernet {
                    paint::ethernet(&ic, cx, cy, theme::WHITE);
                } else {
                    paint::wifi(&ic, cx, cy, theme::WHITE);
                }
                if c.live {
                    if response.clicked() {
                        self.pending.push(Cmd::OpenNetworkFlyout);
                    }
                    if response.secondary_clicked() {
                        self.pending.push(Cmd::OpenNetworkSettings);
                    }
                }
                let status = if !connected {
                    crate::tr!("网络未连接", "Disconnected")
                } else {
                    match env.network_kind {
                        NetworkKind::Wifi => crate::tr!("Wi-Fi · 已连接", "Wi-Fi · Connected"),
                        NetworkKind::Ethernet => crate::tr!("以太网 · 已连接", "Ethernet · Connected"),
                        NetworkKind::Other => crate::tr!("网络已连接", "Internet access"),
                    }
                };
                let tip = crate::tr!(
                    "{}\n左键打开可用网络 · 右键网络设置",
                    "{}\nLeft-click for available networks · Right-click for settings";
                    status
                );
                crate::quota_ui::bar_tooltip(response, tip);
            }
            bar::VOLUME => {
                let (vol, muted) = self.volume_ui.or(env.volume).unwrap_or((50, false));
                let vol = vol.min(100);
                if c.live && response.hovered() {
                    let dy = c.ui.ctx().input(|i| i.raw_scroll_delta.y);
                    if dy.abs() > 0.5 {
                        let raw_step = ((dy / 120.0) * 4.0).round() as i32;
                        let step = if raw_step == 0 {
                            if dy > 0.0 { 2 } else { -2 }
                        } else {
                            raw_step
                        };
                        let nv = (vol as i32 + step).clamp(0, 100) as u32;
                        c.ui.ctx().input_mut(|i| {
                            i.raw_scroll_delta = Vec2::ZERO;
                            i.smooth_scroll_delta = Vec2::ZERO;
                        });
                        self.volume_ui = Some((nv, false));
                        self.volume_quiet_until = self.t + 0.9;
                        self.volume_wheel_until = self.t + 1.2;
                        if nv != vol || muted {
                            self.pending.push(Cmd::SetVolume(nv));
                        }
                    }
                }
                if c.live {
                    if response.clicked() {
                        self.volume_ui = Some((vol, !muted));
                        self.volume_quiet_until = self.t + 0.9;
                        self.volume_wheel_until = 0.0;
                        self.pending.push(Cmd::ToggleMute);
                    }
                    if response.secondary_clicked() {
                        self.pending.push(Cmd::OpenSoundSettings);
                    }
                }
                let (vol, muted) = self.volume_ui.or(env.volume).unwrap_or((vol, muted));
                let vol = vol.min(100);
                if self.t < self.volume_wheel_until && !muted {
                    ic.centered_text(cx, cy, &format!("{vol}"), 10.5, W::Bold, theme::WHITE, H::Center);
                    c.ui.ctx().request_repaint_after_secs((self.volume_wheel_until - self.t).max(0.05) as f32);
                } else {
                    let color = if muted || vol == 0 { theme::GRAY } else { theme::WHITE };
                    paint::speaker(&ic.scaled(cx, cy, 0.82), cx, cy, muted, color);
                }
                let state = if muted {
                    crate::tr!("已静音", "Muted").to_string()
                } else {
                    format!("{vol}%")
                };
                let tip = crate::tr!(
                    "系统音量 {state}\n左键静音 · 滚轮调节 · 右键声音设置",
                    "System volume {state}\nLeft-click to mute · Scroll to adjust · Right-click for sound settings";
                );
                crate::quota_ui::bar_tooltip(response, tip);
            }
            _ => {}
        }
    }

    pub(crate) fn draw_taskbar_bar(
        &mut self,
        c: &Card,
        local_cx: f32,
        layout: &crate::bar_layout::Layout,
        env: &Env,
    ) {
        for slot in [bar::TRAY_OVERFLOW, bar::IME, bar::NETWORK, bar::VOLUME] {
            if let Some(x) = layout.x[slot] {
                let alpha = layout.pet_clearance(slot);
                let sub = c.faded(alpha);
                let sub = if alpha < 0.8 { sub.ghost() } else { sub };
                self.draw_taskbar_button(
                    &sub,
                    local_cx + x,
                    15.0,
                    layout.widths[slot].max(20.0),
                    24.0,
                    false,
                    slot,
                    env,
                );
            }
        }
    }

    pub(crate) fn paint_taskbar_preview(c: &Card, x: f32, slot: usize) {
        match slot {
            bar::TRAY_OVERFLOW => paint::chevron_up(c, x, 15.0, theme::WHITE),
            bar::IME => c.centered_text(x, 15.0, "中", 11.5, W::Semibold, theme::WHITE, H::Center),
            bar::NETWORK => paint::wifi(c, x, 15.0, theme::WHITE),
            bar::VOLUME => paint::speaker(&c.scaled(x, 15.0, 0.82), x, 15.0, false, theme::WHITE),
            _ => {}
        }
    }
}
