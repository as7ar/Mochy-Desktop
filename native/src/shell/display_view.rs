// read-only independent now-playing display window view, reusing the main player's cover, backdrop wash, ambient video edges and synced lyrics

use super::cover_fade;
use super::lyrics;
use super::player::{self, clock, draw_mirror, top_disc, LYRICS_FROM, WARP_SHADE};
use super::player_square::Card;
use super::settings_prefs::{animations_enabled, element_blur_enabled, high_bloom_enabled, romanize_enabled, square_player};
use super::Shell;
use crate::display::DisplayCommand;
use crate::gfx::{Align, Backdrop, Color, Edge, Fill, Layer, Mask, Rect, Scene, TextSystem};
use crate::theme::{bold, font, SURFACE, TEXT};
use crate::ui::{col, div, icon, id, row, sub, text, Curve, El, Ui};

const COVER_FRAC: f32 = 0.475;
const DISSOLVE: f32 = 280.0;
const MIRROR_STRENGTH: f32 = 0.9;
const PANEL_SHADE: f32 = 0.22;
const GLARE_SHADE: f32 = 0.26;
const TITLE_GLARE: f32 = 0.30;
const SQUARE_RADIUS: f32 = 16.0;
const SQUARE_SHADE: f32 = 0.24;
const CORNER_IDLE_SECS: f32 = 2.0;

pub(crate) fn draw(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, h: f32, time: f32) {
    // handle window-only corner button clicks from previous frame (read-only: never controls playback)
    if ui.clicked(id("dp-close")) {
        shell.display.request(DisplayCommand::Close);
    }
    if ui.clicked(id("dp-fullscreen")) {
        shell.display.request(DisplayCommand::ToggleFullscreen);
    }

    let full = Rect::new(0.0, 0.0, w, h);
    let url = shell.current.as_ref().map(|song| song.thumbnail.clone()).unwrap_or_default();
    let anim = animations_enabled(&shell.settings);

    let song = id(shell.current.as_ref().map(|s| s.id.as_str()).unwrap_or(""));
    let yt_active = shell.yt_video_image.is_some();
    let yt_fade = ui.flag(sub(id("dp-yt-bg-fade"), song), yt_active, if anim { 0.55 } else { 0.0 });
    let (edge_left, edge_right, edge_bottom) = shell.yt_ambient.colors(time);

    if yt_fade < 0.999 {
        wash_display(shell, ui, scene, w, h, time, &url, anim);
        scene.fill(full, 0.0, Color::BLACK.with_alpha(WARP_SHADE));
    }
    if yt_fade > 0.001 {
        scene.fill(
            full,
            0.0,
            Fill::Linear {
                from: (0.0, 0.0),
                to: (w, 0.0),
                start: edge_left.with_alpha(yt_fade),
                end: edge_right.with_alpha(yt_fade),
            },
        );
        scene.fill(
            Rect::new(0.0, h * 0.42, w, h * 0.58),
            0.0,
            Fill::Linear {
                from: (0.0, h * 0.42),
                to: (0.0, h),
                start: Color::TRANSPARENT,
                end: edge_bottom.with_alpha(0.65 * yt_fade),
            },
        );
    }

    let square = square_player(&shell.settings);
    if square {
        draw_square_column(shell, ui, scene, text_system, w, h, &url, song, anim);
    } else {
        draw_dissolve_column(shell, ui, scene, text_system, w, h, &url, song, anim, yt_active, yt_fade, edge_left, edge_bottom);
    }

    // right column: synced lyrics using the exact same LyricsLook & renderer, isolated by id("dp-lyrics") and strictly read-only
    let lyric_x = w * LYRICS_FROM;
    let column = Rect::new(lyric_x, 0.0, (w - lyric_x - 20.0).max(200.0), h);
    let scale_pref = (shell.settings.lyrics_size as f32).clamp(0.8, 1.35);
    let size = ((w * 0.032).clamp(32.0, 56.0) * scale_pref).clamp(24.0, 68.0);
    let pad_right = (size * 1.45).max(58.0);
    let look = lyrics::LyricsLook {
        view: id("dp-lyrics"),
        size,
        gap: size * 0.78,
        pad: (h * 0.20, pad_right, h * 0.54, 12.0),
        follow_at: if square { 0.42 } else { 0.34 },
        blur_step: size * 0.055,
        blur_enabled: shell.settings.lyrics_blur && element_blur_enabled(&shell.settings),
        high_bloom: high_bloom_enabled(&shell.settings),
        romanize: romanize_enabled(&shell.settings),
        animations: anim,
        bloom_shader: shell.lyrics_bloom.clone(),
        edge_fade: square,
    };
    let now = shell.lyrics_clock();
    let sung = lyrics::sung_line(&shell.lyrics, now);
    lyrics::follow(ui, &look, &shell.lyrics, sung);
    let words = col().w_full().h_full().child(lyrics::view(ui, &shell.lyrics, sung, &look, now));
    ui.render(scene, text_system, words, column);

    // subtle window-only corner controls (close & fullscreen), auto-dimming when pointer is away
    draw_corner_controls(shell, ui, scene, text_system, w, time, anim);
}

fn wash_display(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, w: f32, h: f32, time: f32, url: &str, anim: bool) {
    let full = Rect::new(0.0, 0.0, w, h);
    let s = scene.scale();
    let soft = cover_fade::cover(ui, id("dp-wash"), url, anim, |u| shell.images.soft(&shell.backend, u));
    let Some(warp_shader) = shell.warp.as_ref() else {
        scene.fill(full, 0.0, Color::hex(0x141414));
        return;
    };
    if soft.gap() > 0.001 {
        scene.fill(full, 0.0, Color::hex(0x141414));
    }
    let warp_t = if shell.settings.animated_backgrounds { time } else { 0.0 };
    for (soft, alpha) in [soft.under, soft.over].into_iter().flatten() {
        let warp = warp_shader
            .effect()
            .float2("resolution", w * s, h * s)
            .float("time", warp_t)
            .float("zoom", player::WARP_ZOOM)
            .image_stretched("image", soft);
        scene.push_opacity(alpha);
        scene.shader_scaled(full, warp, 0.25);
        scene.pop_opacity();
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_dissolve_column(
    shell: &mut Shell,
    ui: &mut Ui,
    scene: &mut Scene,
    text_system: &mut TextSystem,
    w: f32,
    h: f32,
    url: &str,
    song: crate::ui::Id,
    anim: bool,
    yt_active: bool,
    yt_fade: f32,
    edge_left: Color,
    edge_bottom: Color,
) {
    let (s, cw) = (scene.scale(), w * COVER_FRAC);
    let glare = shell.images.glare(url);
    let still = cover_fade::cover(ui, id("dp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, cw, cw, s));
    let live_canvas = shell.yt_video_image.or(shell.canvas_image);
    let canvas_fade = ui.flag(sub(id("dp-canvas-fade"), song), live_canvas.is_some(), if anim { 0.45 } else { 0.0 });
    let sq = cw.min(h * 0.74);

    if yt_fade < 0.999 {
        if let Some(soft) = shell.canvas_bg {
            draw_mirror(scene, soft, cw, sq, w, h, MIRROR_STRENGTH * canvas_fade * (1.0 - yt_fade));
        }
    }

    if live_canvas.is_some() || !still.is_empty() {
        let col_rect = Rect::new(0.0, 0.0, cw, h);
        let overlap = (sq * 0.14).clamp(48.0, 88.0);
        let top_rect = Rect::new(0.0, 0.0, cw, sq);
        let bot_y = (sq - overlap).max(0.0);
        let bot_rect = Rect::new(0.0, bot_y, cw, h - bot_y);

        scene.push_layer(Layer::new(col_rect).mask(Mask::linear((cw - DISSOLVE, 0.0), (cw, 0.0), 1.0, 0.0).eased()));

        if yt_active {
            scene.fill(
                bot_rect,
                0.0,
                Fill::Linear {
                    from: (0.0, bot_rect.y),
                    to: (0.0, h),
                    start: edge_bottom,
                    end: edge_left.lerp(edge_bottom, 0.55),
                },
            );
        } else {
            scene.push_layer(Layer::new(bot_rect).blur(32.0));
            let flipped = [0.0, 1.0, 1.0, 0.22];
            match live_canvas {
                Some(cv) => scene.image_uv(cv, bot_rect, flipped, 0.0, 1.0),
                None => still.draw_uv(scene, bot_rect, flipped, 0.0, 1.0),
            }
            scene.pop_layer();
        }

        scene.push_layer(Layer::new(top_rect).mask(Mask::linear((0.0, sq - overlap), (0.0, sq), 1.0, 0.0).eased()));
        if canvas_fade < 0.999 {
            still.draw(scene, top_rect, 0.0, 1.0);
        }
        if let Some(cv) = live_canvas {
            if canvas_fade > 0.001 {
                scene.image(cv, top_rect, 0.0, canvas_fade);
            }
        }
        scene.pop_layer();

        let seam_h = (sq * 0.30).clamp(96.0, 175.0);
        if !yt_active {
            let prog_y = (sq - seam_h).max(0.0);
            let prog_rect = Rect::new(0.0, prog_y, cw, h - prog_y);
            scene.backdrop(Backdrop::progressive(prog_rect, 38.0, Edge::Bottom).ramp(0.62));
        }

        let foot = Rect::new(0.0, (sq - seam_h * 0.5).max(0.0), cw, h - (sq - seam_h * 0.5).max(0.0));
        scene.fill(
            foot,
            0.0,
            Fill::Linear {
                from: (0.0, foot.y),
                to: (0.0, h),
                start: Color::TRANSPARENT,
                end: Color::BLACK.with_alpha(if yt_active { 0.44 } else { 0.56 }),
            },
        );
        if !yt_active && glare > 0.004 {
            let dark = Color::BLACK.with_alpha(TITLE_GLARE * glare);
            scene.fill(
                foot,
                0.0,
                Fill::Linear {
                    from: (0.0, foot.y),
                    to: (0.0, h * 0.72),
                    start: Color::TRANSPARENT,
                    end: dark,
                },
            );
        }
        scene.pop_layer();

        if !yt_active {
            let band = Backdrop::progressive(Rect::new(cw - DISSOLVE - 50.0, 0.0, DISSOLVE + 110.0, h), 54.0, Edge::Right);
            scene.backdrop(band.mask(Mask::linear((cw, 0.0), (cw + 60.0, 0.0), 1.0, 0.0)));
        }
    }

    let cover_panel = 1.0 - (1.0 - PANEL_SHADE) * (1.0 - GLARE_SHADE * glare);
    let panel = cover_panel * (1.0 - yt_fade) + 0.12 * yt_fade;
    let from = cw - DISSOLVE;
    scene.fill(
        Rect::new(from, 0.0, w - from, h),
        0.0,
        Fill::Linear {
            from: (from, 0.0),
            to: (cw, 0.0),
            start: Color::TRANSPARENT,
            end: Color::BLACK.with_alpha(panel),
        },
    );

    let info = dissolve_info_block(shell, cw, h);
    ui.render(scene, text_system, info, Rect::new(0.0, 0.0, cw, h));
}

fn dissolve_info_block<'a>(shell: &Shell, cw: f32, h: f32) -> El<'a> {
    let song = shell.current.as_ref();
    let (title, from) = match song {
        Some(s) => {
            let album = s.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let artists = s.artist_names();
            (s.title.clone(), if album.is_empty() { artists } else { format!("{album} - {artists}") })
        }
        None => (
            crate::i18n::tr_str("Nothing playing").to_string(),
            crate::i18n::tr_str("Pick a song").to_string(),
        ),
    };
    let pad_x = (cw * 0.11).clamp(36.0, 96.0);
    let title_size = (cw * 0.042).clamp(22.0, 34.0);
    let (position, duration) = (shell.position(), shell.duration());
    let progress = if duration > 0.0 { (position / duration) as f32 } else { 0.0 };

    col()
        .w_full()
        .h_full()
        .justify_end()
        .pad(0.0, pad_x, h * 0.06, pad_x)
        .child(status_badge(shell))
        .child(
            row()
                .align_end()
                .gap(10.0)
                .min_w(0.0)
                .margin(10.0, 0.0, 0.0, 0.0)
                .child(text(title, bold(title_size, TEXT).tracking(-0.045).lines(1)).min_w(0.0))
                .child(
                    text(from, font(14.0, Color::WHITE.with_alpha(0.68)).lines(1))
                        .min_w(0.0)
                        .margin(0.0, 0.0, title_size * 0.14, 0.0),
                ),
        )
        .child(readonly_progress_bar(progress).margin(14.0, 0.0, 0.0, 0.0))
        .child(readonly_time_row(position, duration).margin(6.0, 0.0, 0.0, 0.0))
}

#[allow(clippy::too_many_arguments)]
fn draw_square_column(
    shell: &mut Shell,
    ui: &mut Ui,
    scene: &mut Scene,
    text_system: &mut TextSystem,
    w: f32,
    h: f32,
    url: &str,
    song: crate::ui::Id,
    anim: bool,
) {
    let card = Card::new(w, h);
    let (s, side) = (scene.scale(), card.side);
    scene.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color::BLACK.with_alpha(SQUARE_SHADE));

    let rect = Rect::new(card.x, card.y, side, side);
    let still = cover_fade::cover(ui, id("dp-cover"), url, anim, |u| shell.images.get(&shell.backend, u, side, side, s));
    let live = shell.yt_video_image.or(shell.canvas_image);
    let live_fade = ui.flag(sub(id("dp-canvas-fade"), song), live.is_some(), if anim { 0.45 } else { 0.0 });
    scene.soft(rect.translate(0.0, 18.0), SQUARE_RADIUS, 44.0, Color::BLACK.with_alpha(0.45));
    if still.gap() > 0.001 && live_fade < 0.999 {
        scene.fill(rect, SQUARE_RADIUS, SURFACE);
    }
    if live_fade < 0.999 {
        still.draw(scene, rect, SQUARE_RADIUS, 1.0);
    }
    if let Some(cv) = live.filter(|_| live_fade > 0.001) {
        scene.image(cv, rect, SQUARE_RADIUS, live_fade);
    }
    scene.stroke(rect, SQUARE_RADIUS, 1.0, Color::WHITE.with_alpha(0.10));

    let top = rect.bottom() + 22.0;
    let info = square_info_block(shell, side);
    ui.render(scene, text_system, info, Rect::new(card.x, top, side, (h - top).max(0.0)));
}

fn square_info_block<'a>(shell: &Shell, side: f32) -> El<'a> {
    let (title, from) = match &shell.current {
        Some(s) => {
            let album = s.album.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            let artists = s.artist_names();
            (s.title.clone(), if album.is_empty() { artists } else { format!("{artists} — {album}") })
        }
        None => (
            crate::i18n::tr_str("Nothing playing").to_string(),
            crate::i18n::tr_str("Pick a song").to_string(),
        ),
    };
    let (position, duration) = (shell.position(), shell.duration());
    let progress = if duration > 0.0 { (position / duration) as f32 } else { 0.0 };
    let inset = (side * 0.04).clamp(6.0, 18.0);

    col()
        .w_full()
        .child(
            col()
                .w_full()
                .px(inset)
                .child(readonly_time_row(position, duration))
                .child(readonly_progress_bar(progress).margin(4.0, 0.0, 0.0, 0.0)),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .margin(10.0, 0.0, 0.0, 0.0)
                .align_center()
                .child(text(title, bold(16.0, TEXT).tracking(-0.02).lines(1).align(Align::Center)).w_full())
                .child(text(from, font(14.0, Color::WHITE.with_alpha(0.68)).lines(1).align(Align::Center)).w_full())
                .child(row().margin(6.0, 0.0, 0.0, 0.0).child(status_badge(shell))),
        )
}

fn status_badge<'a>(shell: &Shell) -> El<'a> {
    let (glyph, label) = if shell.buffering() {
        ("graphicEq", "Loading")
    } else if shell.playing() {
        ("play", "Playing")
    } else if shell.current.is_some() {
        ("pause", "Paused")
    } else {
        ("music", "Stopped")
    };
    row()
        .h(24.0)
        .px(10.0)
        .gap(6.0)
        .radius(12.0)
        .align_center()
        .bg(Color::WHITE.with_alpha(0.12))
        .child(icon(glyph, 11.0, Color::WHITE.with_alpha(0.88)))
        .child(text(label, bold(11.5, Color::WHITE.with_alpha(0.88))))
}

// strictly read-only progress bar (no id, no hover/drag/click seek)
fn readonly_progress_bar<'a>(progress: f32) -> El<'a> {
    div()
        .h(4.0)
        .w_full()
        .radius(2.0)
        .bg(Color::WHITE.with_alpha(0.24))
        .clip()
        .child(
            div()
                .absolute(Some(0.0), None, Some(0.0), Some(0.0))
                .w_pct(progress.clamp(0.0, 1.0))
                .bg(Color::WHITE.with_alpha(0.92)),
        )
}

fn readonly_time_row<'a>(position: f64, duration: f64) -> El<'a> {
    row()
        .w_full()
        .justify_between()
        .child(text(clock(position), font(12.5, Color::WHITE.with_alpha(0.72))))
        .child(text(clock(duration), font(12.5, Color::WHITE.with_alpha(0.72))))
}

fn draw_corner_controls(shell: &Shell, ui: &mut Ui, scene: &mut Scene, text_system: &mut TextSystem, w: f32, time: f32, anim: bool) {
    let near = ui.input.pointer.is_some_and(|(x, y)| {
        if shell.mac {
            x > w - 160.0 && y < 100.0
        } else {
            x < 160.0 && y < 100.0
        }
    });
    let last_move = ui.memory::<f32>(id("dp-corner-at"));
    if near || *last_move <= 0.0 {
        *last_move = time;
    }
    let show = near || (time - *last_move) < CORNER_IDLE_SECS;
    let vis = ui.anim(
        id("dp-corners-vis"),
        if show { 1.0 } else { 0.0 },
        if !anim { 0.0 } else if show { 0.22 } else { 0.45 },
        if show { Curve::Ios } else { Curve::FastOutSlowIn },
    );
    let alpha = 0.22 + 0.78 * vis;
    let close = top_disc(ui, id("dp-close"), "close", false);
    let fs = top_disc(ui, id("dp-fullscreen"), "expand", shell.display.fullscreen);
    if shell.mac {
        let bar = row().gap(10.0).opacity(alpha).child(fs).child(close);
        ui.render(scene, text_system, bar, Rect::new(w - 82.0 - 24.0, 24.0, 82.0, 36.0));
    } else {
        let bar = row().gap(10.0).opacity(alpha).child(close).child(fs);
        ui.render(scene, text_system, bar, Rect::new(24.0, 24.0, 82.0, 36.0));
    }
}
