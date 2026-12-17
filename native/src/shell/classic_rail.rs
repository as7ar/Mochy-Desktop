// the corner nav (logo and rail toggle, which never move) and the glass rail that slides out under them

use super::{Metrics, Shell, Tab};
use crate::backend::CollectionId;
use crate::pages::Opened;
use crate::gfx::{Color, Rect, Scene, TextSystem};
use crate::theme::{
    bold, CLASSIC_GLASS_BLUR as GLASS_BLUR, CLASSIC_GLASS_SATURATION as GLASS_SATURATION,
    RAIL_W, RAIL_X, CLASSIC_SURFACE as SURFACE, CLASSIC_TEXT_SECONDARY as TEXT_SECONDARY,
};
use crate::ui::{col, div, icon, id, id_at, image, row, text, El, Id, Ui};
use crate::widgets::{bounce, hover};

// the rail's own glass is a little more see-through than the pill's
const RAIL_TINT: Color = Color::rgba(20.0 / 255.0, 20.0 / 255.0, 22.0 / 255.0, 0.62);

pub(super) fn corner_nav(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text: &mut TextSystem, m: &Metrics) {
    let logo = id("corner-logo");
    let toggle = id("corner-toggle");
    let logo_scale = bounce(ui, logo, 1.08, 0.9);
    let toggle_scale = bounce(ui, toggle, 1.08, 0.9);
    let toggle_glow = hover(ui, toggle);
    let toggle_icon = if shell.sidebar_open { "sidebar" } else { "sidebarExpand" };
    let nav = col()
        .align_center()
        .gap(8.0)
        .pad(6.0, 0.0, 0.0, 0.0)
        .child(row().id(logo).size(34.0, 32.0).center().scale(logo_scale).child(icon("mochy", 26.0, Color::WHITE.with_alpha(0.94))))
        .child(
            row()
                .id(toggle)
                .size(34.0, 34.0)
                .radius(17.0)
                .center()
                .scale(toggle_scale)
                .child(icon(toggle_icon, 17.0, Color::WHITE.with_alpha(0.86 + 0.14 * toggle_glow))),
        );
    ui.render(scene, text, nav, Rect::new(RAIL_X, m.corner_top, RAIL_W, 6.0 + 32.0 + 8.0 + 34.0));
}

// the rail with home, library and search, then playlists, then the profile, and open is how far along its slide it is
pub(super) fn sidebar(shell: &mut Shell, ui: &mut Ui, scene: &mut Scene, text: &mut TextSystem, m: &Metrics, open: f32) {
    let top = m.corner_top - 4.0;
    let rect = Rect::new(RAIL_X, top, RAIL_W, m.height - top - 10.0);
    // it grows from its top edge (transform-origin 50% 0), so the scale's pull toward the centre is undone here
    let s = 0.94 + 0.06 * open;
    let from_top = rect.h * 0.5 * (s - 1.0);

    let nav = col()
        .align_center()
        .gap(5.0)
        .w_full()
        .child(nav_row(ui, id("nav-home"), if shell.tab == Tab::Home { "homeFilled" } else { "home" }, shell.tab == Tab::Home))
        .child(nav_row(ui, id("nav-library"), if shell.tab == Tab::Library { "libraryFilled" } else { "library" }, shell.tab == Tab::Library))
        .child(nav_row(ui, id("nav-local"), if shell.tab == Tab::Local { "folderFilled" } else { "folder" }, shell.tab == Tab::Local))
        .child(nav_row(ui, id("nav-search"), if shell.tab == Tab::Search { "searchFilled" } else { "search" }, shell.tab == Tab::Search));

    // liked, then your playlists and the device playlists you put among them, then a new one
    let mut playlists = col()
        .scroll_y(id("rail-scroll"))
        .no_scrollbar()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .align_center()
        .gap(8.0)
        .pad(2.0, 0.0, 2.0, 0.0)
        .child(liked_button(ui));
    let showing = shell.route.as_ref().and_then(|r| match &r.opened.id {
        CollectionId::Playlist(id) => Some(id.clone()),
        _ => None,
    });
    let mut to_open = None;
    for (i, entry) in rail_playlists(shell).into_iter().enumerate() {
        let me = id_at("rail-playlist", i);
        if ui.clicked(me) {
            to_open = Some(Opened { id: CollectionId::Playlist(entry.id.clone()), title: entry.name.clone(), cover: entry.art.clone() });
        }
        if ui.context_clicked(me) {
            super::sheet::open_item(shell, crate::pages::library::playlist_item(&entry.id, &entry.name), me, None);
        }
        let art = entry.art.as_deref().and_then(|u| shell.covers(scene.scale()).get(u, 32.0, 32.0));
        playlists = playlists.child(playlist_button(ui, me, &entry, art, showing.as_deref() == Some(entry.id.as_str())));
    }
    let playlists = playlists.child(new_button(ui));
    if let Some(opened) = to_open {
        shell.open(opened, None);
    }

    let gear = id("rail-settings");
    let gear_glow = hover(ui, gear);
    let gear_scale = bounce(ui, gear, 1.08, 0.9);
    let gear_btn = row()
        .id(gear)
        .size(36.0, 36.0)
        .radius(18.0)
        .center()
        .no_shrink()
        .bg(Color::WHITE.with_alpha(if shell.settings_ui.open { 0.16 } else { 0.08 * gear_glow }))
        .scale(gear_scale)
        .child(icon("settings", 16.0, Color::WHITE.with_alpha(if shell.settings_ui.open { 1.0 } else { 0.72 + 0.28 * gear_glow })));

    let profile = id("rail-profile");
    let profile_glow = hover(ui, profile);
    let profile_circle = if let Some(tex) = shell.profiles.avatar_tex {
        div()
            .size(30.0, 30.0)
            .radius(15.0)
            .clip()
            .scale(1.0 + 0.07 * profile_glow)
            .child(image(tex).w_full().h_full().radius(15.0))
    } else {
        row()
            .size(30.0, 30.0)
            .radius(15.0)
            .center()
            .scale(1.0 + 0.07 * profile_glow)
            .bg_vertical(Color::rgba(0.894, 0.894, 0.91, 0.96), Color::rgba(0.569, 0.569, 0.596, 0.92))
            .child(icon("profile", 15.0, Color::rgba(0.06, 0.06, 0.07, 0.85)))
    };
    let footer = col()
        .align_center()
        .gap(6.0)
        .child(gear_btn)
        .child(row().id(profile).size(38.0, 38.0).radius(19.0).center().bg(Color::WHITE.with_alpha(0.08 * profile_glow)).child(profile_circle));

    let rail = col()
        .align_center()
        .pad(94.0, 7.0, 10.0, 7.0)
        .radius(20.0)
        .glass(GLASS_BLUR, GLASS_SATURATION)
        .bg(RAIL_TINT)
        .stroke(0.75, Color::WHITE.with_alpha(0.07))
        .shadow(14.0, 36.0, Color::BLACK.with_alpha(0.42))
        .clip()
        .opacity(open)
        .scale(s)
        .offset(-10.0 * (1.0 - open), -6.0 * (1.0 - open) + from_top)
        .child(nav)
        .child(divider())
        .child(playlists)
        .child(divider())
        .child(footer);
    ui.render(scene, text, rail, rect);
}

fn nav_row<'a>(ui: &mut Ui, me: Id, name: &'static str, selected: bool) -> El<'a> {
    let h = hover(ui, me);
    let lit = if selected { 1.0 } else { h };
    row()
        .id(me)
        .size(38.0, 38.0)
        .radius(19.0)
        .center()
        .no_shrink()
        .bg(Color::WHITE.with_alpha(if selected { 0.14 } else { 0.08 * h }))
        .child(icon(name, 17.0, Color::WHITE.with_alpha(0.7 + 0.3 * lit)))
}

fn divider<'a>() -> El<'a> {
    div().size(24.0, 1.0).no_shrink().margin(11.0, 0.0, 11.0, 0.0).bg(Color::WHITE.with_alpha(0.1))
}

// one playlist in the rail, its cover or a picked picture, else its first letter
struct RailPlaylist {
    id: String,
    name: String,
    art: Option<String>,
}

fn rail_playlists(shell: &Shell) -> Vec<RailPlaylist> {
    let Some(snap) = shell.library.snapshot() else { return Vec::new() };
    let mine = snap.playlists.iter();
    let kept = snap.device_playlists.iter().filter(|p| p.in_my_playlists);
    mine.chain(kept)
        .map(|p| {
            // a picked picture is a path on disk; a drawn style key has no picture, so the songs' covers stand in
            let picked = p.cover.as_deref().filter(|c| std::path::Path::new(c).is_absolute()).map(str::to_string);
            RailPlaylist { id: p.id.clone(), name: p.name.clone(), art: picked.or_else(|| p.covers.first().cloned()) }
        })
        .collect()
}

fn playlist_button<'a>(ui: &mut Ui, me: Id, p: &RailPlaylist, art: Option<crate::gfx::ImageId>, open: bool) -> El<'a> {
    let s = bounce(ui, me, 1.06, 0.92);
    let ring = if open { 0.85 } else { hover(ui, me) * 0.22 };
    let face = match art {
        Some(img) => image(img).size(32.0, 32.0).radius(9.0),
        None => {
            let letter: String = p.name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
            row().size(32.0, 32.0).radius(9.0).center().bg(SURFACE).child(text(letter, bold(13.0, Color::WHITE.with_alpha(0.82))))
        }
    };
    row().id(me).size(32.0, 32.0).radius(9.0).no_shrink().stroke(1.5, Color::WHITE.with_alpha(ring)).scale(s).child(face)
}

fn liked_button<'a>(ui: &mut Ui) -> El<'a> {
    let me = id("rail-liked");
    let s = bounce(ui, me, 1.06, 0.92);
    let ring = hover(ui, me) * 0.22;
    row()
        .id(me)
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .no_shrink()
        .bg(SURFACE)
        .stroke(1.5, Color::WHITE.with_alpha(ring))
        .scale(s)
        .child(icon("heartFilled", 15.0, Color::WHITE.with_alpha(0.86)))
}

fn new_button<'a>(ui: &mut Ui) -> El<'a> {
    let me = id("rail-new");
    let h = hover(ui, me);
    let s = bounce(ui, me, 1.08, 0.92);
    let rest = TEXT_SECONDARY.a;
    row()
        .id(me)
        .size(30.0, 30.0)
        .radius(15.0)
        .center()
        .no_shrink()
        .margin(2.0, 0.0, 0.0, 0.0)
        .stroke(1.5, Color::WHITE.with_alpha(0.07 + 0.18 * h))
        .scale(s)
        .child(icon("plus", 14.0, Color::WHITE.with_alpha(rest + (1.0 - rest) * h)))
}
