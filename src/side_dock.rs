//! 左右停靠：岛体贴在屏幕左 / 右边缘，收起时是竖向胶囊，展开后面板从边缘滑出。
//!
//! 展开后的页面内容与顶部停靠完全相同（419 × 140 的横向面板），只是锚点换到侧边；
//! 收起态换成竖排：时间（时 / 分两行）、电池、播放状态、专注倒计时、通知铃铛。
//! AI 额度竖排：环形额度一行一个，余额类图标在上、金额在下。
//! 岛上歌词在侧边停靠时竖排显示（保留任务栏快捷按钮）；吉祥物仅在顶部或底部停靠时显示。

use crate::app::{App, Env, Phase, BAR_H_MIN, BAR_W_MIN, PILL_GAP, PW};
use crate::bar_layout::{self as bar, ResidentItem};
use crate::model::{Dock, IslandShape, ResidentDate};
use crate::paint::{self, Card, H};
use crate::resident_date::ResidentDay;
use crate::theme::{self, size, W};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

/// 侧边停靠时的透明画布（窗口）大小，逻辑点。
pub const SIDE_W: f32 = 500.0;
pub const SIDE_H: f32 = 600.0;
/// 收起时竖向胶囊的厚度。
pub const SIDE_BAR_W: f32 = 36.0;
#[cfg(feature="sdk-js")]
pub(crate) const PINNED_HEIGHT: f32 = 42.0;
/// 岛体中心能离开屏幕竖直中线的预留：展开面板（最高约 236）与肩部、阴影留在屏幕内。
pub const SIDE_HALF_EXTENT: f32 = 150.0;

const SIDE_LYRIC_COVER: f32 = 22.0;
const SIDE_LYRIC_GAP: f32 = 6.0;
const SIDE_LYRIC_TEXT_H: f32 = 224.0;
const SIDE_LYRIC_BARS_H: f32 = 16.0;
const SIDE_LYRIC_DIVIDER_H: f32 = 10.0;
const SIDE_LYRIC_CHAR_CJK: f32 = 14.0;
const SIDE_LYRIC_CHAR_ASCII: f32 = 12.0;
const SIDE_LYRIC_SPACE_H: f32 = 5.0;
const SIDE_LYRIC_ELLIPSIS_H: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum SideItem {
    Clock, Date(f32), Weather, Battery, Music, Focus, Bell, Wireless, Performance(f32), Lyrics(f32),
    TrayOverflow, Ime, Network, Volume,
    #[cfg(feature="sdk-js")]
    Pinned(usize),
    /// AI 额度：账号下标（None 为「+N」）与高度。
    Quota(usize, f32),
}

impl SideItem {
    pub(crate) fn height(self, clock_seconds: bool) -> f32 {
        match self {
            #[cfg(feature="sdk-js")]
            Self::Pinned(_) => PINNED_HEIGHT,
            Self::Performance(h) | Self::Date(h) | Self::Lyrics(h) => h, Self::Clock => if clock_seconds {46.0}else{32.0}, Self::Weather => 40.0, Self::Wireless=>37.0, Self::Battery => 20.0, Self::Music => 18.0, Self::Focus => 22.0, Self::Bell => 22.0, Self::TrayOverflow => 22.0, Self::Ime => 24.0, Self::Network => 22.0, Self::Volume => 24.0, Self::Quota(_, h) => h }
    }
}

impl App {
    pub(crate) fn dock(&self) -> Dock { self.settings.dock }
    pub(crate) fn side(&self) -> bool { self.settings.dock.is_side() }

    fn side_taskbar_items(&self) -> Vec<SideItem> {
        let mut buttons = Vec::new();
        if self.settings.show_tray_overflow { buttons.push(SideItem::TrayOverflow); }
        if self.settings.show_ime { buttons.push(SideItem::Ime); }
        if self.settings.show_network { buttons.push(SideItem::Network); }
        if self.settings.show_volume { buttons.push(SideItem::Volume); }
        if !self.settings.resident_order.is_empty() {
            buttons.sort_by_key(|item| {
                let slot = match item {
                    SideItem::TrayOverflow => bar::TRAY_OVERFLOW,
                    SideItem::Ime => bar::IME,
                    SideItem::Network => bar::NETWORK,
                    SideItem::Volume => bar::VOLUME,
                    _ => return usize::MAX,
                };
                self.settings.resident_order.iter().position(|entry| *entry == ResidentItem::Builtin(slot)).unwrap_or(usize::MAX)
            });
        }
        buttons
    }

    /// 竖向胶囊里依次显示的内容。
    pub(crate) fn side_items(&self) -> Vec<SideItem> {
        if self.side() && self.island_lyrics_active() {
            let buttons = self.side_taskbar_items();
            let buttons_h: f32 = buttons.iter().map(|i| i.height(self.settings.clock_seconds)).sum();
            let divider_h = if buttons.is_empty() { 0.0 } else { SIDE_LYRIC_DIVIDER_H };
            let chrome_h = SIDE_LYRIC_COVER + SIDE_LYRIC_GAP * 2.0 + SIDE_LYRIC_BARS_H + divider_h;
            let max_lyrics_h = (self.resident_limit() - 14.0 - buttons_h).max(chrome_h + 42.0);
            let lyrics_h = (chrome_h + SIDE_LYRIC_TEXT_H).min(max_lyrics_h);
            let mut items = Vec::with_capacity(1 + buttons.len());
            items.push(SideItem::Lyrics(lyrics_h));
            items.extend(buttons);
            return items;
        }
        let mut items = Vec::new();
        if self.settings.show_clock {items.push(SideItem::Clock);}
        match self.settings.resident_date {
            ResidentDate::Off=>{},
            ResidentDate::Gregorian=>items.push(SideItem::Date(20.0)),
            ResidentDate::LunarOnly | ResidentDate::Lunar=>items.push(SideItem::Date(44.0)),
        }
        if self.weather_pill().is_some() {items.push(SideItem::Weather);}
        if !self.wireless_resident().is_empty(){items.push(SideItem::Wireless);}
        if self.settings.show_battery && self.resident_power.0.is_some() { items.push(SideItem::Battery); }
        if self.performance_on_bar() {items.push(SideItem::Performance(self.settings.performance_bar.side_height(self.live_performance_metrics(),&self.settings.performance_metric_order)));}
        if self.media.is_music() { items.push(SideItem::Music); }
        if self.pomo.running { items.push(SideItem::Focus); }
        items.extend(self.quota_side_items().into_iter().map(|(index, h)| SideItem::Quota(index, h)));
        if self.settings.show_tray_overflow { items.push(SideItem::TrayOverflow); }
        if self.settings.show_ime { items.push(SideItem::Ime); }
        if self.settings.show_network { items.push(SideItem::Network); }
        if self.settings.show_volume { items.push(SideItem::Volume); }
        if self.notification_bell().is_some() { items.push(SideItem::Bell); }
        #[cfg(feature="sdk-js")]
        items.extend((0..self.pinned_displays.len()).map(SideItem::Pinned));
        if !self.settings.resident_order.is_empty() {
            items.sort_by_key(|item| {
                let slot = match item {
                    SideItem::Clock | SideItem::Date(_) => bar::CLOCK,
                    SideItem::Weather => bar::WEATHER,
                    SideItem::Battery => bar::BATTERY,
                    SideItem::Music | SideItem::Lyrics(_) => bar::MUSIC,
                    SideItem::Focus => bar::FOCUS,
                    SideItem::Wireless => bar::BLUETOOTH,
                    SideItem::Performance(_) => bar::PERFORMANCE,
                    SideItem::Quota(..) => bar::QUOTA,
                    SideItem::TrayOverflow => bar::TRAY_OVERFLOW,
                    SideItem::Ime => bar::IME,
                    SideItem::Network => bar::NETWORK,
                    SideItem::Volume => bar::VOLUME,
                    SideItem::Bell => bar::BELL,
                    #[cfg(feature="sdk-js")]
                    SideItem::Pinned(index) => return self.settings.resident_order.iter().position(|entry| {
                        matches!(entry, ResidentItem::Plugin(id) if *id == self.pinned_displays[*index].plugin)
                    }).unwrap_or(usize::MAX),
                };
                self.settings.resident_order.iter().position(|entry| *entry == ResidentItem::Builtin(slot)).unwrap_or(usize::MAX)
            });
        }
        items
    }

    /// 收起时竖向胶囊的长度。
    pub(crate) fn side_bar_len(&self) -> f32 {
        14.0 + self.side_items().iter().map(|i| i.height(self.settings.clock_seconds)).sum::<f32>()
    }

    /// 收起态尺寸（屏幕宽 × 高）。极简模式是贴边的一小段竖线。
    pub(crate) fn side_base_size(&self, minimal: bool) -> (f32, f32) {
        if minimal { (BAR_H_MIN, BAR_W_MIN) } else { (SIDE_BAR_W, self.side_bar_len().min(self.resident_limit())) }
    }

    fn side_gap(&self) -> f32 {
        if self.settings.island_shape == IslandShape::Pill { PILL_GAP } else { 0.0 }
    }

    /// 宽 `w`、高 `h` 的岛体在画布 `win` 里的位置：上下停靠水平居中贴边，
    /// 左右停靠贴边、竖直居中。
    pub(crate) fn island_rect(&self, win: Rect, w: f32, h: f32) -> Rect {
        let gap = self.side_gap();
        match self.dock() {
            Dock::Top => Rect::from_min_size(Pos2::new(win.center().x - w / 2.0, win.top() + gap), Vec2::new(w, h)),
            Dock::Bottom => Rect::from_min_size(Pos2::new(win.center().x - w / 2.0, win.bottom() - gap - h), Vec2::new(w, h)),
            Dock::Left => Rect::from_min_size(Pos2::new(win.left() + gap, win.center().y - h / 2.0), Vec2::new(w, h)),
            Dock::Right => Rect::from_min_size(Pos2::new(win.right() - gap - w, win.center().y - h / 2.0), Vec2::new(w, h)),
        }
    }

    /// 展开面板（页面内容）的左上角。
    pub(crate) fn content_origin(&self, win: Rect) -> Pos2 {
        let height=if self.dock()==Dock::Bottom {self.h.pos}else{self.page_height.pos};
        self.island_rect(win, PW, height).min
    }

    /// 侧边停靠的命中区域：收起时是胶囊外扩几点并一直延伸到屏幕边缘，展开时是整个面板。
    pub(crate) fn side_hit_rect(&self, win: Rect, p: f32, page_height: f32) -> Rect {
        let rect = if p > 0.04 || self.open {
            self.island_rect(win, PW, page_height).expand2(Vec2::new(4.0, 2.0))
        } else {
            let (w, h) = (self.w.pos, self.h.pos);
            self.island_rect(win, w, h).expand2(Vec2::new(4.0, 6.0))
        };
        // 光标推到屏幕最边上也要能唤出岛（胶囊离边缘有一小段空隙）。
        match self.dock() {
            Dock::Left => Rect::from_min_max(Pos2::new(win.left(), rect.top()), rect.max),
            Dock::Right => Rect::from_min_max(rect.min, Pos2::new(win.right(), rect.bottom())),
            Dock::Top | Dock::Bottom => rect,
        }
    }

    /// 毛玻璃取样点（画布坐标）：岛体外侧上下左右各取几处估计身后明暗。
    pub fn backdrop_points(&self, horizontal_width: f32) -> Vec<(f32, f32)> {
        match self.dock() {
            Dock::Top | Dock::Bottom => {
                let cx = horizontal_width / 2.0;
                let bottom = crate::app::WIN_H - 6.0;
                let y=|v| if self.dock()==Dock::Bottom {crate::app::WIN_H-v} else {v};
                vec![(cx - 270.0, y(6.0)), (cx - 270.0, y(26.0)), (cx + 270.0, y(6.0)), (cx + 270.0, y(26.0)), (cx - 130.0, y(bottom)), (cx, y(bottom)), (cx + 130.0, y(bottom))]
            }
            dock => {
                let (near, far) = if dock == Dock::Left { (6.0, SIDE_W - 6.0) } else { (SIDE_W - 6.0, 6.0) };
                let mid = if dock == Dock::Left { 26.0 } else { SIDE_W - 26.0 };
                let cy = SIDE_H / 2.0;
                vec![(near, cy - 170.0), (mid, cy - 170.0), (near, cy + 170.0), (mid, cy + 170.0), (far, cy - 60.0), (far, cy), (far, cy + 60.0)]
            }
        }
    }

    /// 竖向胶囊的内容。`c` 的原点是胶囊左上角。
    pub(crate) fn side_bar(&mut self, c: &Card, width: f32, height: f32, env: &Env, resident_day: Option<&ResidentDay>) {
        let items = self.side_items();
        let has_taskbar_buttons = items.iter().any(|item| matches!(item, SideItem::TrayOverflow | SideItem::Ime | SideItem::Network | SideItem::Volume));
        let total: f32 = items.iter().map(|i| i.height(self.settings.clock_seconds)).sum();
        let cx = width / 2.0;
        let fitted=c.scaled(cx,height/2.0,(self.resident_limit()/(total+14.0)).min(1.0));
        let c=&fitted;
        let mut y = (height - total) / 2.0;
        for item in items {
            let h = item.height(self.settings.clock_seconds);
            let mid = y + h / 2.0;
            match item {
                SideItem::Clock => {
                    let text=self.settings.clock_text(&env.clock);
                    let (hour, minute) = side_clock(&text);
                    let top=mid-if self.settings.clock_seconds {8.0}else{1.0};
                    c.text(cx, top, &hour, 13.5, W::Bold, theme::WHITE, H::Center);
                    c.text(cx, top + 14.0, &minute, 13.5, W::Bold, theme::WHITE, H::Center);
                    if self.settings.clock_seconds {c.text(cx,top+28.0,text.rsplit(':').next().unwrap_or("--"),12.0,W::Bold,theme::GRAY,H::Center);}
                }
                SideItem::Date(_) => if let Some(day)=resident_day {day.draw_side(c,cx,mid);},
                SideItem::Weather => self.draw_side_weather(c,cx,mid),
                SideItem::Wireless=>self.draw_wireless_side(c,cx,mid),
                SideItem::Battery => paint::battery(c, cx, mid, env.battery, env.charging, 0.72),
                SideItem::Music => paint::playback_bars(c, cx, mid, self.t, self.media.playing, theme::WHITE),
                SideItem::Lyrics(h) => self.draw_side_lyrics(c, cx, y, h, has_taskbar_buttons),
                SideItem::Focus => {
                    let minutes = (self.pomo.remaining / 60.0).ceil().max(0.0) as u32;
                    let color = if self.pomo.phase == Phase::Focus { theme::RED_TOP } else { theme::GREEN };
                    c.circle(cx, mid - 5.0, 3.0, color);
                    c.text(cx, mid + 9.0, &format!("{minutes}′"), size::TINY, W::Semibold, theme::WHITE, H::Center);
                }
                SideItem::Performance(h) => self.side_performance(c,cx,mid,h),
                SideItem::Quota(index, h) => self.draw_quota_side(c, cx, mid, h, index),
                SideItem::TrayOverflow => self.draw_taskbar_button(c, cx, mid, width, h, true, bar::TRAY_OVERFLOW, env),
                SideItem::Ime => self.draw_taskbar_button(c, cx, mid, width, h, true, bar::IME, env),
                SideItem::Network => self.draw_taskbar_button(c, cx, mid, width, h, true, bar::NETWORK, env),
                SideItem::Volume => self.draw_taskbar_button(c, cx, mid, width, h, true, bar::VOLUME, env),
                #[cfg(feature="sdk-js")]
                SideItem::Pinned(index) => if let Some(display) = self.pinned_displays.get(index) {
                    let width = display.side_width(width);
                    if c.live && c.rect(cx - width / 2.0, mid - h / 2.0, width, h).intersect(c.painter.clip_rect()).is_positive() {
                        self.visible_plugin_pins.push(index);
                    }
                    if let Some(rect) = display.entry_rect(c, cx, mid, width, true) {
                        self.pinned_entry_rects.push((self.dock(),rect));
                    }
                    let (click, repaint_after, animating) =
                        display.draw_side(c, cx, mid, width, self.pinned_canvas_theme(),
                            self.plugins.pinned_name(&display.plugin),
                            self.plugins.navigation_icon(&display.plugin));
                    self.pinned_frame.include(repaint_after, animating);
                    if let Some(primary) = click {
                        let id=display.plugin.clone();
                        self.click_pinned(c.ui.ctx(),&id,primary);
                    }
                },
                SideItem::Bell => {
                    if let Some(at)=self.notification_bell(){
                        paint::bell(&c.scaled(cx, mid, 1.1), cx, mid, theme::WHITE, paint::bell_swing(self.t - at));
                        c.circle(cx + 4.0, mid - 4.5, 2.0, Color32::from_rgb(255, 72, 72));
                    }
                }
            }
            y += h;
        }
    }

    fn draw_side_lyrics(&mut self, c: &Card, cx: f32, top: f32, height: f32, has_divider: bool) {
        let art_left = cx - SIDE_LYRIC_COVER / 2.0;
        if let Some((image, texture)) = &self.music_artwork {
            let [w, h] = image.size;
            let uv_size = if w > h { egui::vec2(h as f32 / w as f32, 1.0) } else { egui::vec2(1.0, w as f32 / h as f32) };
            let uv = Rect::from_center_size(Pos2::new(0.5, 0.5), uv_size);
            c.painter.add(egui::epaint::RectShape::filled(c.rect(art_left, top, SIDE_LYRIC_COVER, SIDE_LYRIC_COVER), 6.0 * c.s, Color32::WHITE).with_texture(texture.id(), uv));
        } else {
            c.fill(art_left, top, SIDE_LYRIC_COVER, SIDE_LYRIC_COVER, 6.0, theme::CARD);
            paint::note(c, cx, top + SIDE_LYRIC_COVER / 2.0, 13.0, theme::WHITE);
        }
        let divider_h = if has_divider { SIDE_LYRIC_DIVIDER_H } else { 0.0 };
        let text_top = top + SIDE_LYRIC_COVER + SIDE_LYRIC_GAP;
        let text_h = (height - SIDE_LYRIC_COVER - SIDE_LYRIC_GAP * 2.0 - SIDE_LYRIC_BARS_H - divider_h).max(24.0);
        let content = self.island_lyric_content();
        let ink = if content.is_accent_white { theme::WHITE } else { theme::GRAY };
        let (tokens, truncated, step_id) = if content.is_title {
            let (tokens, truncated) = truncate_vertical_lyric(&content.text, text_h);
            (tokens, truncated, 0usize)
        } else {
            let pages = vertical_lyric_pages(&content.text, text_h);
            let page_idx = pick_vertical_lyric_page(&pages, content.progress);
            let tokens = pages.into_iter().nth(page_idx).unwrap_or_default();
            (tokens, false, content.index.map_or(0, |idx| idx * 64 + page_idx + 1))
        };
        let seq_id = egui::Id::new("side-island-lyric-seq");
        let anim_id = egui::Id::new("side-island-lyric-line");
        let seq = c.ui.ctx().data_mut(|data| {
            let (last, count) = *data.get_temp_mut_or_default::<(usize, usize)>(seq_id);
            if !self.ly.island_animation_started {
                data.insert_temp(seq_id, (step_id, 0usize));
                0usize
            } else if last != step_id {
                let next = count.wrapping_add(1);
                data.insert_temp(seq_id, (step_id, next));
                next
            } else {
                count
            }
        });
        if !self.ly.island_animation_started {
            c.ui.ctx().animate_value_with_time(anim_id, seq as f32, 0.0);
            self.ly.island_animation_started = true;
        }
        let shown = c.ui.ctx().animate_value_with_time(anim_id, seq as f32, 0.18);
        let fade = 1.0 - (seq as f32 - shown).abs().min(1.0);
        let text_card = c.clipped(cx - 17.0, text_top, 34.0, text_h).faded(0.35 + 0.65 * fade);
        let content_h = vertical_tokens_height(&tokens) + if truncated { SIDE_LYRIC_ELLIPSIS_H } else { 0.0 };
        let mut cy = text_top + ((text_h - content_h) / 2.0).max(0.0) + (1.0 - fade) * 4.0;
        let mut buf = [0u8; 4];
        for token in tokens {
            match token {
                VerticalToken::Space => cy += SIDE_LYRIC_SPACE_H,
                VerticalToken::Char(ch) => {
                    let step = vertical_char_step(ch);
                    text_card.centered_text(cx, cy + step / 2.0, ch.encode_utf8(&mut buf), 11.5, W::Semibold, ink, H::Center);
                    cy += step;
                }
            }
        }
        if truncated {
            let dot_mid = cy + SIDE_LYRIC_ELLIPSIS_H / 2.0;
            for dy in [-3.0, 0.0, 3.0] {
                text_card.circle(cx, dot_mid + dy, 1.0, ink);
            }
        }
        let bars_mid = text_top + text_h + SIDE_LYRIC_GAP + SIDE_LYRIC_BARS_H / 2.0;
        paint::playback_bars(c, cx, bars_mid, self.t, self.media.playing, theme::WHITE);
        if has_divider {
            let div_y = top + height - SIDE_LYRIC_DIVIDER_H / 2.0;
            c.fill(cx - 8.0, div_y - 0.5, 16.0, 1.0, 0.5, paint::alpha(theme::GRAY, 0.35));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VerticalToken {
    Char(char),
    Space,
}

fn vertical_char_step(ch: char) -> f32 {
    if ch.is_ascii() { SIDE_LYRIC_CHAR_ASCII } else { SIDE_LYRIC_CHAR_CJK }
}

fn vertical_token_height(tok: VerticalToken) -> f32 {
    match tok {
        VerticalToken::Char(ch) => vertical_char_step(ch),
        VerticalToken::Space => SIDE_LYRIC_SPACE_H,
    }
}

fn vertical_tokens_height(tokens: &[VerticalToken]) -> f32 {
    tokens.iter().copied().map(vertical_token_height).sum()
}

fn tokenize_vertical(text: &str) -> Vec<VerticalToken> {
    let mut tokens = Vec::new();
    for ch in text.trim().chars() {
        if matches!(ch, '\u{200b}'..='\u{200f}' | '\u{fe0e}' | '\u{fe0f}' | '\u{feff}') {
            continue;
        }
        if ch.is_whitespace() {
            if !tokens.is_empty() && tokens.last() != Some(&VerticalToken::Space) {
                tokens.push(VerticalToken::Space);
            }
        } else {
            tokens.push(VerticalToken::Char(ch));
        }
    }
    while tokens.last() == Some(&VerticalToken::Space) {
        tokens.pop();
    }
    tokens
}

fn split_vertical_greedy(tokens: &[VerticalToken], limit: f32) -> Vec<Vec<VerticalToken>> {
    let mut pages = Vec::new();
    let mut current: Vec<VerticalToken> = Vec::new();
    let mut current_h = 0.0_f32;
    let mut last_break: Option<usize> = None;
    let recompute = |buf: &[VerticalToken]| -> (f32, Option<usize>) {
        let mut h = 0.0_f32;
        let mut brk = None;
        for (i, &tok) in buf.iter().enumerate() {
            if tok == VerticalToken::Space && h >= limit * 0.45 {
                brk = Some(i);
            }
            h += vertical_token_height(tok);
        }
        (h, brk)
    };
    for &tok in tokens {
        if tok == VerticalToken::Space {
            if current.is_empty() || current.last() == Some(&VerticalToken::Space) {
                continue;
            }
            if current_h >= limit * 0.45 {
                last_break = Some(current.len());
            }
            current.push(tok);
            current_h += SIDE_LYRIC_SPACE_H;
            continue;
        }
        let step = vertical_token_height(tok);
        let has_char = current.iter().any(|t| matches!(t, VerticalToken::Char(_)));
        if has_char && current_h + step > limit {
            if let Some(brk) = last_break {
                let mut tail = current.split_off(brk + 1);
                current.pop();
                while current.last() == Some(&VerticalToken::Space) {
                    current.pop();
                }
                if !current.is_empty() {
                    pages.push(current);
                }
                while tail.first() == Some(&VerticalToken::Space) {
                    tail.remove(0);
                }
                current = tail;
                let (h, b) = recompute(&current);
                current_h = h;
                last_break = b;
                let tail_has_char = current.iter().any(|t| matches!(t, VerticalToken::Char(_)));
                if tail_has_char && current_h + step > limit {
                    while current.last() == Some(&VerticalToken::Space) {
                        current.pop();
                    }
                    if !current.is_empty() {
                        pages.push(current);
                    }
                    current = Vec::new();
                    current_h = 0.0;
                    last_break = None;
                }
            } else {
                while current.last() == Some(&VerticalToken::Space) {
                    current.pop();
                }
                if !current.is_empty() {
                    pages.push(current);
                }
                current = Vec::new();
                current_h = 0.0;
                last_break = None;
            }
        }
        current.push(tok);
        current_h += step;
    }
    while current.last() == Some(&VerticalToken::Space) {
        current.pop();
    }
    if !current.is_empty() {
        pages.push(current);
    }
    pages
}

fn vertical_lyric_pages(text: &str, max_h: f32) -> Vec<Vec<VerticalToken>> {
    let tokens = tokenize_vertical(text);
    if tokens.is_empty() {
        return vec![Vec::new()];
    }
    let greedy = split_vertical_greedy(&tokens, max_h);
    if greedy.len() > 1 {
        let total = vertical_tokens_height(&tokens);
        let balanced_limit = (total / greedy.len() as f32 + SIDE_LYRIC_CHAR_CJK).min(max_h);
        let balanced = split_vertical_greedy(&tokens, balanced_limit);
        if balanced.len() <= greedy.len()
            && balanced.iter().all(|page| vertical_tokens_height(page) <= max_h + 0.01)
        {
            return balanced;
        }
    }
    greedy
}

fn pick_vertical_lyric_page(pages: &[Vec<VerticalToken>], progress: f32) -> usize {
    let total: usize = pages
        .iter()
        .map(|page| page.iter().filter(|tok| matches!(tok, VerticalToken::Char(_))).count())
        .sum();
    if total == 0 {
        return 0;
    }
    let target = progress.clamp(0.0, 1.0) * total as f32;
    let mut count = 0usize;
    pages
        .iter()
        .position(|page| {
            count += page.iter().filter(|tok| matches!(tok, VerticalToken::Char(_))).count();
            target < count as f32
        })
        .unwrap_or_else(|| pages.len().saturating_sub(1))
}

fn truncate_vertical_lyric(text: &str, max_h: f32) -> (Vec<VerticalToken>, bool) {
    let tokens = tokenize_vertical(text);
    if vertical_tokens_height(&tokens) <= max_h {
        return (tokens, false);
    }
    let limit = (max_h - SIDE_LYRIC_ELLIPSIS_H).max(SIDE_LYRIC_CHAR_CJK);
    let mut kept = Vec::new();
    let mut h = 0.0_f32;
    for tok in tokens {
        let step = vertical_token_height(tok);
        if h + step > limit && kept.iter().any(|t| matches!(t, VerticalToken::Char(_))) {
            break;
        }
        kept.push(tok);
        h += step;
    }
    while kept.last() == Some(&VerticalToken::Space) {
        kept.pop();
    }
    (kept, true)
}

/// 竖排时间：「09:41」→ 「09」「41」；12 小时制去掉上午 / 下午等文字。
pub(crate) fn side_clock(text: &str) -> (String, String) {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit() || *c == ':').collect();
    match digits.split_once(':') {
        Some((h, m)) if !h.is_empty() => (h.to_string(), m.chars().take(2).collect()),
        _ => ("--".into(), "--".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_splits_into_two_lines() {
        assert_eq!(side_clock("09:41"), ("09".into(), "41".into()));
        assert_eq!(side_clock("下午 9:05"), ("9".into(), "05".into()));
        assert_eq!(side_clock("--:--"), ("--".into(), "--".into()));
    }

    fn tokens_text(tokens: &[VerticalToken]) -> String {
        tokens
            .iter()
            .map(|tok| match tok {
                VerticalToken::Char(ch) => *ch,
                VerticalToken::Space => ' ',
            })
            .collect()
    }

    #[test]
    fn vertical_lyric_pages_breaks_at_spaces_and_balances_long_lines() {
        let short = vertical_lyric_pages("慢慢走过这段时光", SIDE_LYRIC_TEXT_H);
        assert_eq!(short.len(), 1);
        assert_eq!(tokens_text(&short[0]), "慢慢走过这段时光");

        let spaced = vertical_lyric_pages(
            "故事的小黄花 从出生那年就飘着 童年的荡秋千 随记忆一直晃到现在",
            SIDE_LYRIC_TEXT_H,
        );
        assert_eq!(spaced.len(), 2);
        assert_eq!(tokens_text(&spaced[0]), "故事的小黄花 从出生那年就飘着");
        assert_eq!(tokens_text(&spaced[1]), "童年的荡秋千 随记忆一直晃到现在");
        assert!(spaced.iter().all(|page| vertical_tokens_height(page) <= SIDE_LYRIC_TEXT_H + 0.01));

        let unspaced = vertical_lyric_pages("一二三四五六七八九十甲乙丙丁戊己庚辛壬", SIDE_LYRIC_TEXT_H);
        assert_eq!(unspaced.len(), 2);
        let counts: Vec<usize> = unspaced.iter().map(|p| p.len()).collect();
        assert!(counts.iter().all(|&c| (8..=11).contains(&c)), "长句应均匀分成两页：{counts:?}");
    }

    #[test]
    fn pick_vertical_lyric_page_follows_progress() {
        let pages = vertical_lyric_pages(
            "故事的小黄花 从出生那年就飘着 童年的荡秋千 随记忆一直晃到现在",
            SIDE_LYRIC_TEXT_H,
        );
        assert_eq!(pick_vertical_lyric_page(&pages, 0.0), 0);
        assert_eq!(pick_vertical_lyric_page(&pages, 0.2), 0);
        assert_eq!(pick_vertical_lyric_page(&pages, 0.8), 1);
    }

    #[test]
    fn truncate_vertical_lyric_respects_max_height() {
        let (short, short_truncated) = truncate_vertical_lyric("晴天", SIDE_LYRIC_TEXT_H);
        assert!(!short_truncated);
        assert_eq!(tokens_text(&short), "晴天");

        let long_title = "这是一首非常非常非常非常非常非常非常非常非常非常非常长的歌名";
        let (kept, truncated) = truncate_vertical_lyric(long_title, SIDE_LYRIC_TEXT_H);
        assert!(truncated);
        assert!(vertical_tokens_height(&kept) + SIDE_LYRIC_ELLIPSIS_H <= SIDE_LYRIC_TEXT_H + 0.01);
    }
}
