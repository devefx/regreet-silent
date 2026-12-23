// SPDX-FileCopyrightText: 2022 The ReGreet Authors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Setup for using the greeter as a Relm4 component

use std::path::PathBuf;

use relm4::{
    AsyncComponentSender,
    component::{AsyncComponent, AsyncComponentParts},
    gtk::{
        gdk::Texture,
        gio::File,
        glib::{self, GString},
        prelude::*,
    },
    prelude::*,
};
use tracing::{debug, info, warn};

use crate::config::BgFit;

use super::messages::{CommandMsg, InputMsg, UserSessInfo};
use super::model::{Greeter, InputMode, Updates};
use super::templates::Ui;

mod blur_background {
    use relm4::gtk::{self, glib, prelude::*, subclass::prelude::*};
    use std::cell::{Cell, RefCell};

    pub struct BlurBackgroundInner {
        texture: RefCell<Option<gtk::gdk::Texture>>,
        radius: Cell<f64>,
    }

    impl Default for BlurBackgroundInner {
        fn default() -> Self {
            Self {
                texture: RefCell::new(None),
                radius: Cell::new(0.0),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for BlurBackgroundInner {
        const NAME: &'static str = "RegreetBlurBackground";
        type Type = super::BlurBackground;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("blur-background");
        }
    }

    impl ObjectImpl for BlurBackgroundInner {}

    impl WidgetImpl for BlurBackgroundInner {
        fn measure(
            &self,
            _orientation: gtk::Orientation,
            _for_size: i32,
        ) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let width = self.obj().width() as f64;
            let height = self.obj().height() as f64;
            let texture = self.texture.borrow();
            let Some(texture) = texture.as_ref() else {
                return;
            };
            let radius = self.radius.get();
            if radius > 0.0 {
                snapshot.push_blur(radius);
            }
            let tw = texture.width() as f64;
            let th = texture.height() as f64;
            if tw > 0.0 && th > 0.0 {
                // Match CSS `background-size: cover` exactly so the blurred
                // lock screen and sharp login screen share the same framing.
                let scale = (width / tw).max(height / th);
                let dw = tw * scale;
                let dh = th * scale;
                let x = (width - dw) / 2.0;
                let y = (height - dh) / 2.0;
                snapshot.append_texture(
                    texture,
                    &gtk::graphene::Rect::new(x as f32, y as f32, dw as f32, dh as f32),
                );
            }
            if radius > 0.0 {
                snapshot.pop();
            }
        }
    }

    glib::wrapper! {
        pub struct BlurBackground(ObjectSubclass<BlurBackgroundInner>)
            @extends gtk::Widget,
            @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
    }

    impl Default for BlurBackground {
        fn default() -> Self {
            glib::Object::builder().build()
        }
    }

    impl BlurBackground {
        pub fn set_texture(&self, texture: Option<gtk::gdk::Texture>) {
            *self.imp().texture.borrow_mut() = texture;
            self.queue_draw();
        }

        pub fn set_radius(&self, radius: f64) {
            self.imp().radius.set(radius);
            self.queue_draw();
        }
    }
}

pub use blur_background::BlurBackground;

/// Load GTK settings from the greeter config.
fn setup_settings(model: &Greeter, root: &gtk::ApplicationWindow) {
    let settings = root.settings();
    let config = if let Some(config) = model.config.get_gtk_settings() {
        config
    } else {
        return;
    };

    debug!(
        "Setting dark theme: {}",
        config.application_prefer_dark_theme
    );
    settings.set_gtk_application_prefer_dark_theme(config.application_prefer_dark_theme);

    if let Some(cursor_theme) = &config.cursor_theme_name {
        debug!("Setting cursor theme: {cursor_theme}");
        settings.set_gtk_cursor_theme_name(config.cursor_theme_name.as_deref());
    };

    debug!("Setting cursor blink: {}", config.cursor_blink);
    settings.set_gtk_cursor_blink(config.cursor_blink);
    // Keep the cursor blinking much longer than GTK's 60s default (0 is out of range).
    settings.set_gtk_cursor_blink_timeout(86400);

    if let Some(font) = &config.font_name {
        debug!("Setting font: {font}");
        settings.set_gtk_font_name(config.font_name.as_deref());
    };

    if let Some(icon_theme) = &config.icon_theme_name {
        debug!("Setting icon theme: {icon_theme}");
        settings.set_gtk_icon_theme_name(config.icon_theme_name.as_deref());
    };

    if let Some(theme) = &config.theme_name {
        debug!("Setting theme: {theme}");
        settings.set_gtk_theme_name(config.theme_name.as_deref());
    };
}

/// Populate the user and session combo boxes with entries.
fn setup_users_sessions(model: &Greeter, widgets: &GreeterWidgets) {
    // The user that is shown during initial login
    let mut initial_username = None;
    // The session that is shown during initial login, used when there is no last-used session for
    // the chosen user.

    // Populate the usernames combo box.
    for (user, username) in model.sys_util.get_users().iter() {
        debug!("Found user: {user}");
        if initial_username.is_none() {
            initial_username = Some(username.clone());
        }
        widgets.ui.usernames_box.append(Some(username), user);
    }

    // Populate the sessions combo box, preferring Niri as the initial session.
    let mut session_names: Vec<String> = model.sys_util.get_sessions().keys().cloned().collect();
    session_names.sort();
    for session in &session_names {
        debug!("Found session: {session}");
        widgets.ui.sessions_box.append(Some(session), session);
    }
    let initial_session = session_names
        .iter()
        .find(|name| name.to_lowercase().contains("niri"))
        .cloned()
        .or_else(|| session_names.first().cloned());

    // If the last user is known, show their login initially.
    if let Some(last_user) = model.cache.get_last_user() {
        initial_username = Some(last_user.to_string());
    } else if let Some(user) = &initial_username {
        info!("Using first found user '{user}' as initial user");
    }

    // Set the user shown initially at login.
    if !widgets
        .ui
        .usernames_box
        .set_active_id(initial_username.as_deref())
    {
        if let Some(user) = &initial_username {
            warn!("Couldn't find user '{user}' to set as the initial user");
        }
    }

    // If there's no last-used session for the initial user, then the sessions box won't have
    // anything chosen, and thus remain empty. So detect this case (which should be
    // mutually-exclusive) with setting the initial user as above.
    if let Some(user) = &initial_username {
        if !model.cache.has_last_session(user)
            && initial_session.is_some()
            && !widgets
                .ui
                .sessions_box
                .set_active_id(initial_session.as_deref())
        {
            if let Some(sess) = &initial_session {
                warn!("Couldn't find session '{sess}' to set as the initial session");
            }
        }
    }
    setup_session_menu(model, widgets);
}

fn session_icon_name(session: &str) -> &'static str {
    let lower = session.to_lowercase();
    for icon in [
        "hyprland", "plasma", "gnome", "ubuntu", "sway", "awesome", "qtile", "i3", "bspwm",
        "dwm", "xfce", "cinnamon", "niri", "mango", "umbriel",
    ] {
        if lower.contains(icon) {
            return icon;
        }
    }
    "default"
}

fn update_session_button(button: &gtk::Button, session: &str) {
    let Some(child) = button.child() else { return; };
    let Ok(content) = child.downcast::<gtk::Box>() else { return; };

    if let Some(icon_widget) = content.first_child() {
        if let Ok(icon) = icon_widget.downcast::<gtk::Image>() {
            for icon_name in [
                "hyprland", "plasma", "gnome", "ubuntu", "sway", "awesome", "qtile", "i3",
                "bspwm", "dwm", "xfce", "cinnamon", "niri", "mango", "umbriel", "default",
            ] {
                icon.remove_css_class(&format!("session-{icon_name}"));
            }
            icon.add_css_class(&format!("session-{}", session_icon_name(session)));
        }
    }
    if let Some(label_widget) = content.last_child() {
        if let Ok(label) = label_widget.downcast::<gtk::Label>() {
            label.set_label(session);
        }
    }
}

/// SilentSDDM-style lock screen -> login transition (mirrors Main.qml):
/// - lockScreen/loginScreen opacity 150ms
/// - background blurMax 32 -> 0 over 400ms
/// - loginContainer scale 0.5 -> 1.0 over 200ms
fn reveal_login(
    lock: &gtk::Revealer,
    login: &gtk::Revealer,
    secret: &gtk::PasswordEntry,
    blur_layer: &BlurBackground,
    blur_radius: &std::rc::Rc<std::cell::Cell<f64>>,
    login_container: &gtk::Box,
) {
    if !lock.reveals_child() {
        return;
    }
    lock.set_reveal_child(false);
    login.set_reveal_child(true);
    secret.grab_focus();

    // Background blur (32 -> 0) over 400ms, linear like QML PropertyAnimation.
    let blur = blur_layer.clone();
    let radius = blur_radius.clone();
    let start = std::time::Instant::now();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f64() / 0.4).min(1.0);
        radius.set(32.0 * (1.0 - t));
        blur.set_radius(radius.get());
        if t >= 1.0 {
            blur.set_visible(false);
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });

    // Login container scale (0.5 -> 1.0) over 200ms, linear like QML NumberAnimation.
    let provider = gtk::CssProvider::new();
    let display = login_container.display();
    provider.load_from_data(
        ".login-container { transform: scale(0.5); transform-origin: center; }",
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    let start = std::time::Instant::now();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f64() / 0.2).min(1.0);
        let scale = 0.5 + 0.5 * t;
        provider.load_from_data(&format!(
            ".login-container {{ transform: scale({scale:.4}); transform-origin: center; }}"
        ));
        if t >= 1.0 {
            gtk::style_context_remove_provider_for_display(&display, &provider);
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });
}

/// Reverse transition (login -> lock screen) triggered by Escape.
fn hide_login(
    lock: &gtk::Revealer,
    login: &gtk::Revealer,
    secret: &gtk::PasswordEntry,
    blur_layer: &BlurBackground,
    blur_radius: &std::rc::Rc<std::cell::Cell<f64>>,
    login_container: &gtk::Box,
) {
    if !login.reveals_child() {
        return;
    }
    secret.set_text("");
    login.set_reveal_child(false);
    lock.set_reveal_child(true);

    // Background blur (0 -> 32) over 400ms.
    blur_layer.set_visible(true);
    blur_radius.set(0.0);
    blur_layer.set_radius(0.0);
    let blur = blur_layer.clone();
    let radius = blur_radius.clone();
    let start = std::time::Instant::now();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f64() / 0.4).min(1.0);
        let r = 32.0 * t;
        radius.set(r);
        blur.set_radius(r);
        if t >= 1.0 {
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });

    // Login container scale (1.0 -> 0.5) over 200ms.
    let provider = gtk::CssProvider::new();
    let display = login_container.display();
    provider.load_from_data(
        ".login-container { transform: scale(1.0); transform-origin: center; }",
    );
    gtk::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1,
    );
    let start = std::time::Instant::now();
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        let t = (start.elapsed().as_secs_f64() / 0.2).min(1.0);
        let scale = 1.0 - 0.5 * t;
        provider.load_from_data(&format!(
            ".login-container {{ transform: scale({scale:.4}); transform-origin: center; }}"
        ));
        if t >= 1.0 {
            gtk::style_context_remove_provider_for_display(&display, &provider);
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });
}

const LAYOUT_US_ROWS: [&[&str]; 3] = [
    &["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
    &["a", "s", "d", "f", "g", "h", "j", "k", "l"],
    &["z", "x", "c", "v", "b", "n", "m"],
];
const LAYOUT_DE_ROWS: [&[&str]; 3] = [
    &["q", "w", "e", "r", "t", "z", "u", "i", "o", "p"],
    &["a", "s", "d", "f", "g", "h", "j", "k", "l"],
    &["y", "x", "c", "v", "b", "n", "m"],
];
const LAYOUT_FR_ROWS: [&[&str]; 3] = [
    &["a", "z", "e", "r", "t", "y", "u", "i", "o", "p"],
    &["q", "s", "d", "f", "g", "h", "j", "k", "l", "m"],
    &["w", "x", "c", "v", "b", "n"],
];
const SYMBOL_ROWS: [&[&str]; 3] = [
    &["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["-", "/", ":", ";", "(", ")", "€", "&", "@", "\""],
    &["#", ".", ",", "?", "!", "'", "*"],
];

struct KeyboardLayout {
    name: &'static str,
    long_name: &'static str,
    short: &'static str,
    rows: &'static [&'static [&'static str]; 3],
}

const KEYBOARD_LAYOUTS: [KeyboardLayout; 3] = [
    KeyboardLayout {
        name: "English (US)",
        long_name: "English (United States)",
        short: "US",
        rows: &LAYOUT_US_ROWS,
    },
    KeyboardLayout {
        name: "Deutsch",
        long_name: "German (Germany)",
        short: "DE",
        rows: &LAYOUT_DE_ROWS,
    },
    KeyboardLayout {
        name: "Français",
        long_name: "French (France)",
        short: "FR",
        rows: &LAYOUT_FR_ROWS,
    },
];

struct KeyboardState {
    layout: usize,
    shift: bool,
    symbols: bool,
}

fn active_editable(
    secret: &gtk::PasswordEntry,
    visible: &gtk::Entry,
) -> Option<(bool, String)> {
    if secret.is_visible() {
        Some((true, secret.text().to_string()))
    } else if EntryExt::is_visible(visible) {
        Some((false, visible.text().to_string()))
    } else {
        None
    }
}

fn focus_secret_end(secret: &gtk::PasswordEntry) {
    secret.grab_focus();
    let len = secret.text().chars().count() as i32;
    secret.set_position(len);
    secret.select_region(len, len);
}

fn focus_entry_end(entry: &gtk::Entry) {
    entry.grab_focus();
    let len = EditableExt::text(entry).chars().count() as i32;
    entry.set_position(len);
    entry.select_region(len, len);
}

fn insert_key_text(
    secret: &gtk::PasswordEntry,
    visible: &gtk::Entry,
    text: &str,
) {
    let mut pos = -1;
    if secret.is_visible() {
        if secret.selection_bounds().is_some() {
            secret.delete_selection();
        }
        secret.insert_text(text, &mut pos);
        focus_secret_end(secret);
    } else if EntryExt::is_visible(visible) {
        if visible.selection_bounds().is_some() {
            visible.delete_selection();
        }
        visible.insert_text(text, &mut pos);
        focus_entry_end(visible);
    }
}

fn backspace_key(secret: &gtk::PasswordEntry, visible: &gtk::Entry) {
    if secret.is_visible() {
        if secret.selection_bounds().is_some() {
            secret.delete_selection();
            focus_secret_end(secret);
            return;
        }
    } else if EntryExt::is_visible(visible) && visible.selection_bounds().is_some() {
        visible.delete_selection();
        focus_entry_end(visible);
        return;
    }
    let Some((is_secret, text)) = active_editable(secret, visible) else {
        return;
    };
    let len = text.chars().count() as i32;
    if len > 0 {
        if is_secret {
            secret.delete_text(len - 1, len);
            focus_secret_end(secret);
        } else {
            visible.delete_text(len - 1, len);
            focus_entry_end(visible);
        }
    }
}

fn make_char_button(
    label: &str,
    text: &str,
    secret: &gtk::PasswordEntry,
    visible: &gtk::Entry,
) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("key");
    button.set_focus_on_click(false);
    let secret = secret.clone();
    let visible = visible.clone();
    let text = text.to_string();
    button.connect_clicked(move |_| {
        insert_key_text(&secret, &visible, &text);
    });
    button
}

fn rebuild_keyboard(
    panel: &gtk::Box,
    state: &std::rc::Rc<std::cell::RefCell<KeyboardState>>,
    secret: &gtk::PasswordEntry,
    visible: &gtk::Entry,
    login_button: &gtk::Button,
) {
    while let Some(child) = panel.first_child() {
        panel.remove(&child);
    }
    panel.set_spacing(6);

    let (layout, shift, symbols) = {
        let s = state.borrow();
        (s.layout, s.shift, s.symbols)
    };
    let layout = &KEYBOARD_LAYOUTS[layout.min(KEYBOARD_LAYOUTS.len() - 1)];

    let make_row = || {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.add_css_class("keyboard-row");
        row.set_halign(gtk::Align::Center);
        row
    };

    if symbols {
        let rows = &SYMBOL_ROWS;
        for (row_index, keys) in rows.iter().enumerate() {
            let row = make_row();
            for key in keys.iter() {
                row.append(&make_char_button(key, key, secret, visible));
            }
            if row_index == 2 {
                // Backspace at the end of the symbol rows.
                let backspace = gtk::Button::new();
                backspace.add_css_class("key");
                backspace.add_css_class("key-special");
                backspace.add_css_class("key-backspace");
                backspace.set_focus_on_click(false);
                backspace.set_size_request(72, 36);
                let secret = secret.clone();
                let visible = visible.clone();
                backspace.connect_clicked(move |_| backspace_key(&secret, &visible));
                row.append(&backspace);
            }
            panel.append(&row);
        }
    } else {
        for (row_index, keys) in layout.rows.iter().enumerate() {
            let row = make_row();
            if row_index == 2 {
                let shift_button = gtk::Button::new();
                shift_button.add_css_class("key");
                shift_button.add_css_class("key-special");
                shift_button.add_css_class("key-shift");
                if shift {
                    shift_button.add_css_class("active");
                }
                shift_button.set_focus_on_click(false);
                shift_button.set_size_request(72, 36);
                let state = state.clone();
                let panel = panel.clone();
                let secret = secret.clone();
                let visible = visible.clone();
                let login_button = login_button.clone();
                shift_button.connect_clicked(move |_| {
                    let mut s = state.borrow_mut();
                    s.shift = !s.shift;
                    drop(s);
                    rebuild_keyboard(&panel, &state, &secret, &visible, &login_button);
                });
                row.append(&shift_button);
            }
            for key in keys.iter() {
                let text = if shift {
                    key.to_uppercase()
                } else {
                    key.to_string()
                };
                row.append(&make_char_button(&text, &text, secret, visible));
            }
            if row_index == 2 {
                let backspace = gtk::Button::new();
                backspace.add_css_class("key");
                backspace.add_css_class("key-special");
                backspace.add_css_class("key-backspace");
                backspace.set_focus_on_click(false);
                backspace.set_size_request(72, 36);
                let secret = secret.clone();
                let visible = visible.clone();
                backspace.connect_clicked(move |_| backspace_key(&secret, &visible));
                row.append(&backspace);
            }
            panel.append(&row);
        }
    }

    // Bottom row: symbols/layout toggle, space, enter.
    let bottom = make_row();
    let toggle = gtk::Button::with_label(if symbols { "ABC" } else { "?123" });
    toggle.add_css_class("key");
    toggle.add_css_class("key-special");
    toggle.add_css_class("key-symbols");
    toggle.set_focus_on_click(false);
    toggle.set_size_request(72, 36);
    {
        let state = state.clone();
        let panel = panel.clone();
        let secret = secret.clone();
        let visible = visible.clone();
        let login_button = login_button.clone();
        toggle.connect_clicked(move |_| {
            let mut s = state.borrow_mut();
            s.symbols = !s.symbols;
            s.shift = false;
            drop(s);
            rebuild_keyboard(&panel, &state, &secret, &visible, &login_button);
        });
    }
    bottom.append(&toggle);

    let space = gtk::Button::with_label("");
    space.add_css_class("key");
    space.set_focus_on_click(false);
    space.set_size_request(220, 36);
    {
        let secret = secret.clone();
        let visible = visible.clone();
        space.connect_clicked(move |_| insert_key_text(&secret, &visible, " "));
    }
    bottom.append(&space);

    let enter = gtk::Button::new();
    enter.add_css_class("key");
    enter.add_css_class("key-special");
    enter.add_css_class("key-enter");
    enter.set_focus_on_click(false);
    enter.set_size_request(96, 36);
    {
        let login_button = login_button.clone();
        enter.connect_clicked(move |_| login_button.emit_clicked());
    }
    bottom.append(&enter);
    panel.append(&bottom);
}

struct UserAvatarEntry {
    username: String,
    full_name: String,
    frame: gtk::ScrolledWindow,
    picture: gtk::Picture,
}

struct UserSelectorState {
    active: usize,
    expanded: bool,
}

fn user_avatar_path(username: &str) -> Option<String> {
    for path in [
        format!("/home/{username}/.face"),
        format!("/var/lib/AccountsService/icons/{username}"),
    ] {
        if std::path::Path::new(&path).exists() {
            return Some(path);
        }
    }
    None
}

fn update_user_selector(
    selector: &gtk::Fixed,
    entries: &std::rc::Rc<std::cell::RefCell<Vec<UserAvatarEntry>>>,
    state: &std::rc::Rc<std::cell::RefCell<UserSelectorState>>,
) {
    let st = state.borrow();
    let entries = entries.borrow();
    let count = entries.len();
    for (index, entry) in entries.iter().enumerate() {
        let is_active = index == st.active;
        let size = if is_active { 120 } else { 80 };
        entry.frame.set_size_request(size, size);
        entry.frame.set_min_content_width(size);
        entry.frame.set_min_content_height(size);
        entry.frame.set_max_content_width(size);
        entry.frame.set_max_content_height(size);
        entry.frame.remove_css_class("active");
        entry.frame.remove_css_class("inactive");
        entry.frame.add_css_class(if is_active { "active" } else { "inactive" });
        entry.picture.remove_css_class("active");
        entry.picture.remove_css_class("inactive");
        entry.picture.add_css_class(if is_active { "active" } else { "inactive" });
        if is_active {
            entry.frame.set_opacity(1.0);
            entry.frame.set_visible(true);
        } else {
            entry.frame.set_opacity(0.35);
            entry.frame.set_visible(st.expanded);
        }
        let offset = index as i32 - st.active as i32;
        let x = if is_active {
            240.0
        } else {
            300.0 + offset as f64 * 110.0 - 40.0
        };
        let y = if is_active { 0.0 } else { 20.0 };
        selector.move_(&entry.frame, x, y);
        let tooltip = if count > 1 {
            if is_active {
                if st.expanded {
                    "Close user selection"
                } else {
                    "Select user"
                }
            } else {
                entry.full_name.as_str()
            }
        } else {
            entry.full_name.as_str()
        };
        entry.frame.set_tooltip_text(Some(tooltip));
    }
}

fn setup_user_selector(model: &Greeter, widgets: &GreeterWidgets) {
    let mut users: Vec<(String, String)> = Vec::new();
    for (full_name, username) in model.sys_util.get_users().iter() {
        if !users.iter().any(|(u, _)| u == username) {
            users.push((username.clone(), full_name.clone()));
        }
    }
    users.sort_by(|a, b| a.0.cmp(&b.0));
    if users.is_empty() {
        return;
    }
    let current = widgets
        .ui
        .usernames_box
        .active_id()
        .map(|id| id.to_string())
        .or_else(|| model.cache.get_last_user().map(|u| u.to_string()));
    let active = current
        .and_then(|c| users.iter().position(|(u, _)| u == &c))
        .unwrap_or(0);

    let entries = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    for (username, full_name) in users.iter() {
        let frame = gtk::ScrolledWindow::new();
        frame.add_css_class("avatar-frame");
        frame.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Never);
        frame.set_overflow(gtk::Overflow::Hidden);
        frame.set_halign(gtk::Align::Center);
        frame.set_valign(gtk::Align::Center);
        if users.len() > 1 {
            frame.set_cursor_from_name(Some("pointer"));
        }
        let picture = gtk::Picture::new();
        picture.add_css_class("avatar");
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_halign(gtk::Align::Fill);
        picture.set_valign(gtk::Align::Fill);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_can_shrink(true);
        if let Some(path) = user_avatar_path(username) {
            picture.set_filename(Some(path));
        }
        frame.set_child(Some(&picture));
        widgets.ui.user_selector.put(&frame, 0.0, 0.0);
        entries.borrow_mut().push(UserAvatarEntry {
            username: username.clone(),
            full_name: full_name.clone(),
            frame,
            picture,
        });
    }
    let state = std::rc::Rc::new(std::cell::RefCell::new(UserSelectorState {
        active,
        expanded: false,
    }));

    let len = entries.borrow().len();
    for index in 0..len {
        let frame = entries.borrow()[index].frame.clone();
        let entries_c = entries.clone();
        let state_c = state.clone();
        let selector = widgets.ui.user_selector.clone();
        let usernames_box = widgets.ui.usernames_box.clone();
        let secret = widgets.ui.secret_entry.clone();
        let gesture = gtk::GestureClick::new();
        gesture.connect_pressed(move |_, _, _, _| {
            if entries_c.borrow().len() <= 1 {
                return;
            }
            let clicked_active = {
                let mut st = state_c.borrow_mut();
                let clicked_active = index == st.active;
                if clicked_active {
                    st.expanded = !st.expanded;
                } else {
                    st.active = index;
                    st.expanded = false;
                }
                clicked_active
            };
            if !clicked_active {
                let username = entries_c.borrow()[index].username.clone();
                usernames_box.set_active_id(Some(&username));
            }
            // Return focus to the password field after switching or collapsing.
            if !clicked_active || !state_c.borrow().expanded {
                focus_secret_end(&secret);
            }
            update_user_selector(&selector, &entries_c, &state_c);
        });
        frame.add_controller(gesture);
    }
    update_user_selector(&widgets.ui.user_selector, &entries, &state);

    // Clicking outside collapses the user list.
    {
        let selector = widgets.ui.user_selector.clone();
        let login_layer = widgets.ui.login_layer.clone();
        let entries = entries.clone();
        let state = state.clone();
        let click = gtk::GestureClick::new();
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(move |_, _, x, y| {
            if !state.borrow().expanded {
                return;
            }
            let inside = selector
                .compute_bounds(&login_layer)
                .map(|r| {
                    let rx = r.x() as f64;
                    let ry = r.y() as f64;
                    x >= rx
                        && x <= rx + r.width() as f64
                        && y >= ry
                        && y <= ry + r.height() as f64
                })
                .unwrap_or(false);
            if !inside {
                state.borrow_mut().expanded = false;
                update_user_selector(&selector, &entries, &state);
            }
        });
        widgets.ui.login_layer.add_controller(click);
    }

    // Mouse wheel cycles users while the list is expanded.
    {
        let selector = widgets.ui.user_selector.clone();
        let entries = entries.clone();
        let state = state.clone();
        let usernames_box = widgets.ui.usernames_box.clone();
        let secret = widgets.ui.secret_entry.clone();
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        scroll.connect_scroll(move |_, _dx, dy| {
            if !state.borrow().expanded || dy == 0.0 {
                return gtk::glib::Propagation::Proceed;
            }
            let count = entries.borrow().len();
            if count <= 1 {
                return gtk::glib::Propagation::Proceed;
            }
            let next = {
                let st = state.borrow();
                if dy > 0.0 {
                    (st.active + 1) % count
                } else {
                    (st.active + count - 1) % count
                }
            };
            if next != state.borrow().active {
                state.borrow_mut().active = next;
                let username = entries.borrow()[next].username.clone();
                usernames_box.set_active_id(Some(&username));
                focus_secret_end(&secret);
                update_user_selector(&selector, &entries, &state);
            }
            gtk::glib::Propagation::Stop
        });
        widgets.ui.login_layer.add_controller(scroll);
    }
}

fn setup_keyboard(widgets: &GreeterWidgets) {
    let state = std::rc::Rc::new(std::cell::RefCell::new(KeyboardState {
        layout: 0,
        shift: false,
        symbols: false,
    }));

    // Build the layout popup list.
    let list = gtk::ListBox::new();
    list.add_css_class("layout-list");
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_focusable(true);
    for layout in &KEYBOARD_LAYOUTS {
        let row = gtk::ListBoxRow::new();
        row.add_css_class("layout-row");
        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.add_css_class("layout-row-content");
        let icon = gtk::Image::new();
        icon.add_css_class("layout-row-icon");
        icon.set_size_request(35, 35);
        let labels = gtk::Box::new(gtk::Orientation::Vertical, 0);
        labels.set_valign(gtk::Align::Center);
        labels.set_hexpand(true);
        let name = gtk::Label::new(Some(layout.name));
        name.set_xalign(0.0);
        name.add_css_class("layout-row-label");
        let long_name = gtk::Label::new(Some(layout.long_name));
        long_name.set_xalign(0.0);
        long_name.add_css_class("layout-row-sublabel");
        labels.append(&name);
        labels.append(&long_name);
        content.append(&icon);
        content.append(&labels);
        row.set_child(Some(&content));
        list.append(&row);
    }
    let scrolled = gtk::ScrolledWindow::new();
    scrolled.add_css_class("layout-scrolled");
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_min_content_width(170);
    scrolled.set_max_content_height(300);
    scrolled.set_propagate_natural_height(true);
    scrolled.set_child(Some(&list));
    widgets.ui.layout_menu.append(&scrolled);

    // Initial keyboard build and selection.
    rebuild_keyboard(
        &widgets.ui.keyboard_panel,
        &state,
        &widgets.ui.secret_entry,
        &widgets.ui.visible_entry,
        &widgets.ui.login_button,
    );
    if let Some(row) = list.row_at_index(0) {
        list.select_row(Some(&row));
    }
    widgets.ui.language_button.set_tooltip_text(Some(&format!(
        "Keyboard layout: {}",
        KEYBOARD_LAYOUTS[0].name
    )));

    // Language button opens/closes the layout popup.
    {
        let menu = widgets.ui.layout_menu.clone();
        let backdrop = widgets.ui.layout_backdrop.clone();
        let button = widgets.ui.language_button.clone();
        let session_menu = widgets.ui.session_menu.clone();
        let session_backdrop = widgets.ui.session_backdrop.clone();
        let list = list.clone();
        button.clone().connect_clicked(move |_| {
            let show = !menu.is_visible();
            session_menu.set_visible(false);
            session_backdrop.set_visible(false);
            menu.set_visible(show);
            backdrop.set_visible(show);
            if show {
                button.add_css_class("active");
                list.grab_focus();
            } else {
                button.remove_css_class("active");
            }
        });
    }

    // Backdrop click closes the layout popup.
    {
        let menu = widgets.ui.layout_menu.clone();
        let backdrop = widgets.ui.layout_backdrop.clone();
        let button = widgets.ui.language_button.clone();
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            menu.set_visible(false);
            backdrop.set_visible(false);
            button.remove_css_class("active");
        });
        widgets.ui.layout_backdrop.add_controller(click);
    }

    // Selecting a layout updates state + virtual keyboard and closes the popup.
    {
        let state = state.clone();
        let panel = widgets.ui.keyboard_panel.clone();
        let secret = widgets.ui.secret_entry.clone();
        let visible = widgets.ui.visible_entry.clone();
        let login_button = widgets.ui.login_button.clone();
        let menu = widgets.ui.layout_menu.clone();
        let backdrop = widgets.ui.layout_backdrop.clone();
        let button = widgets.ui.language_button.clone();
        list.connect_row_activated(move |_, row| {
            let index = row.index().max(0) as usize;
            if index >= KEYBOARD_LAYOUTS.len() {
                return;
            }
            state.borrow_mut().layout = index;
            state.borrow_mut().shift = false;
            state.borrow_mut().symbols = false;
            rebuild_keyboard(&panel, &state, &secret, &visible, &login_button);
            button.set_tooltip_text(Some(&format!(
                "Keyboard layout: {}",
                KEYBOARD_LAYOUTS[index].name
            )));
            menu.set_visible(false);
            backdrop.set_visible(false);
            button.remove_css_class("active");
        });
    }

    // Keyboard navigation inside the layout popup.
    {
        let list_for_keys = list.clone();
        let menu = widgets.ui.layout_menu.clone();
        let backdrop = widgets.ui.layout_backdrop.clone();
        let button = widgets.ui.language_button.clone();
        let key_controller = gtk::EventControllerKey::new();
        key_controller.connect_key_pressed(move |_, keyval, _, _| match keyval {
            gtk::gdk::Key::Up | gtk::gdk::Key::Down => {
                let len = KEYBOARD_LAYOUTS.len() as i32;
                let current = list_for_keys
                    .selected_row()
                    .map(|row| row.index())
                    .unwrap_or(0);
                let next = if keyval == gtk::gdk::Key::Up {
                    (current - 1 + len) % len
                } else {
                    (current + 1) % len
                };
                if let Some(row) = list_for_keys.row_at_index(next) {
                    list_for_keys.select_row(Some(&row));
                }
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::Return
            | gtk::gdk::Key::KP_Enter
            | gtk::gdk::Key::space
            | gtk::gdk::Key::Escape => {
                menu.set_visible(false);
                backdrop.set_visible(false);
                button.remove_css_class("active");
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        });
        list.add_controller(key_controller);
    }

    // Keyboard button toggles the on-screen keyboard.
    {
        let panel = widgets.ui.keyboard_panel.clone();
        let button = widgets.ui.keyboard_button.clone();
        let secret = widgets.ui.secret_entry.clone();
        button.set_focus_on_click(false);
        button.clone().connect_clicked(move |_| {
            let show = !panel.is_visible();
            panel.set_visible(show);
            if show {
                button.add_css_class("active");
            } else {
                button.remove_css_class("active");
            }
            // Always return focus to the password field so the button does not
            // keep its :focus highlight after the keyboard is hidden.
            focus_secret_end(&secret);
        });
    }
}

fn setup_session_menu(model: &Greeter, widgets: &GreeterWidgets) {
    // SilentSDDM-style button content: a 30px icon cell followed by the label.
    let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    content.add_css_class("session-button-content");
    let icon = gtk::Image::new();
    icon.add_css_class("session-button-icon");
    icon.set_size_request(30, 30);
    let label = gtk::Label::new(None);
    label.add_css_class("session-button-label");
    label.set_xalign(0.0);
    label.set_hexpand(true);
    content.append(&icon);
    content.append(&label);
    widgets.ui.session_button.set_child(Some(&content));

    let list = gtk::ListBox::new();
    list.add_css_class("session-list");
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_focusable(true);

    let mut sessions: Vec<String> = model.sys_util.get_sessions().keys().cloned().collect();
    sessions.sort();
    for session in &sessions {
        let row = gtk::ListBoxRow::new();
        row.add_css_class("session-row");

        let content = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        content.add_css_class("session-row-content");

        let icon = gtk::Image::new();
        icon.add_css_class("session-row-icon");
        icon.add_css_class(&format!("session-{}", session_icon_name(session)));
        icon.set_size_request(30, 30);

        let label = gtk::Label::new(Some(session));
        label.set_xalign(0.0);
        label.set_hexpand(true);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.add_css_class("session-row-label");

        content.append(&icon);
        content.append(&label);
        row.set_child(Some(&content));
        list.append(&row);
    }

    let scrolled = gtk::ScrolledWindow::new();
    scrolled.add_css_class("session-scrolled");
    scrolled.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scrolled.set_min_content_width(190);
    scrolled.set_max_content_height(300);
    scrolled.set_propagate_natural_height(true);
    scrolled.set_child(Some(&list));
    widgets.ui.session_menu.append(&scrolled);

    // Toggle the panel from the session button.
    {
        let menu = widgets.ui.session_menu.clone();
        let backdrop = widgets.ui.session_backdrop.clone();
        let list = list.clone();
        widgets.ui.session_button.connect_clicked(move |_| {
            let show = !menu.is_visible();
            menu.set_visible(show);
            backdrop.set_visible(show);
            if show {
                list.grab_focus();
            }
        });
    }

    // Clicking outside the panel closes it (SilentSDDM CloseOnPressOutside).
    {
        let menu = widgets.ui.session_menu.clone();
        let backdrop = widgets.ui.session_backdrop.clone();
        let click = gtk::GestureClick::new();
        click.connect_pressed(move |_, _, _, _| {
            menu.set_visible(false);
            backdrop.set_visible(false);
        });
        widgets.ui.session_backdrop.add_controller(click);
    }

    // Keyboard navigation: Up/Down wraps, Enter/Space/Escape closes.
    {
        let list_for_keys = list.clone();
        let sessions_for_keys = sessions.clone();
        let menu_for_keys = widgets.ui.session_menu.clone();
        let backdrop_for_keys = widgets.ui.session_backdrop.clone();
        let key_controller = gtk::EventControllerKey::new();
        key_controller.connect_key_pressed(move |_, keyval, _, _| match keyval {
            gtk::gdk::Key::Up | gtk::gdk::Key::Down => {
                if sessions_for_keys.is_empty() {
                    return gtk::glib::Propagation::Stop;
                }
                let current = list_for_keys
                    .selected_row()
                    .map(|row| row.index())
                    .unwrap_or(0);
                let len = sessions_for_keys.len() as i32;
                let next = if keyval == gtk::gdk::Key::Up {
                    (current - 1 + len) % len
                } else {
                    (current + 1) % len
                };
                if let Some(row) = list_for_keys.row_at_index(next) {
                    list_for_keys.select_row(Some(&row));
                }
                gtk::glib::Propagation::Stop
            }
            gtk::gdk::Key::Return
            | gtk::gdk::Key::KP_Enter
            | gtk::gdk::Key::space
            | gtk::gdk::Key::Escape => {
                menu_for_keys.set_visible(false);
                backdrop_for_keys.set_visible(false);
                gtk::glib::Propagation::Stop
            }
            _ => gtk::glib::Propagation::Proceed,
        });
        list.add_controller(key_controller);
    }

    // Sync the hidden ComboBoxText and the visible button with list selection.
    let sessions_box = widgets.ui.sessions_box.clone();
    let session_button = widgets.ui.session_button.clone();
    let sessions_for_select = sessions.clone();
    list.connect_row_selected(move |_, row| {
        let Some(row) = row else { return; };
        let index = row.index();
        if index < 0 || index as usize >= sessions_for_select.len() {
            return;
        }
        let session = &sessions_for_select[index as usize];
        sessions_box.set_active_id(Some(session));
        update_session_button(&session_button, session);
    });

    // Collapse the panel after a row is clicked/activated (keyboard Up/Down
    // only changes selection and keeps the panel open for browsing).
    {
        let menu = widgets.ui.session_menu.clone();
        let backdrop = widgets.ui.session_backdrop.clone();
        list.connect_row_activated(move |_, _| {
            menu.set_visible(false);
            backdrop.set_visible(false);
        });
    }

    let active = widgets
        .ui
        .sessions_box
        .active_id()
        .map(|id| id.to_string())
        .or_else(|| sessions.first().cloned());
    if let Some(active) = active {
        update_session_button(&widgets.ui.session_button, &active);
        if let Some(index) = sessions.iter().position(|s| s == &active) {
            if let Some(row) = list.row_at_index(index as i32) {
                list.select_row(Some(&row));
            }
        }
    }
}

async fn load_image(path: &str) -> Result<Option<Texture>, Box<glycin::ErrorCtx>> {
    // The `?` operator cannot automatically box custom errors inside async blocks in some cases,
    // so we explicitly wrap the `glycin::ErrorCtx` in a `Box` using `.map_err(Box::new)`.
    let image = glycin::Loader::new(File::for_path(path))
        .load()
        .await
        .map_err(Box::new)?;

    let texture = image.next_frame().await.map_err(Box::new)?.texture();

    if image.next_frame().await.is_ok() {
        // Another frame available, so this image is animated; fall back to GStreamer.
        Ok(None)
    } else {
        Ok(Some(texture))
    }
}

async fn setup_background(model: &Greeter, widgets: &GreeterWidgets) {
    let Some(bg_path) = model.config.get_background() else {
        return;
    };

    // The method .ok() converts Result to Option, discarding the boxed error,
    // and .flatten() flattens Option<Option<Texture>> to Option<Texture>.
    if let Some(texture) = load_image(bg_path).await.ok().flatten() {
        widgets.ui.background.set_paintable(Some(&texture));
    } else {
        let media = gtk::MediaFile::for_filename(bg_path);
        media.set_loop(true);
        media.play();
        widgets.ui.background.set_paintable(Some(&media));
    };
}

/// The info required to initialize the greeter
pub struct GreeterInit {
    pub config_path: PathBuf,
    pub css_path: PathBuf,
    pub demo: bool,
}

#[relm4::component(pub, async)]
impl AsyncComponent for Greeter {
    type Input = InputMsg;
    type Output = ();
    type Init = GreeterInit;
    type CommandOutput = CommandMsg;

    view! {
        // The `view!` macro needs a proper widget, not a template, as the root.
        #[name = "window"]
        gtk::ApplicationWindow {
            // Name the UI widget, otherwise the inner children cannot be accessed by name.
            #[name = "ui"]
            #[template]
            Ui {
                #[template_child]
                background,

                #[template_child]
                blur_layer,

                #[template_child]
                lock_revealer,

                #[template_child]
                login_revealer,

                #[template_child]
                lock_screen,

                #[template_child]
                login_layer,

                #[template_child]
                login_container,

                #[template_child]
                user_selector,

                #[template_child]
                date_label,

                #[template_child]
                press_key_label,

                #[template_child]
                clock_frame {
                    model.clock.widget(),
                },

                #[template_child]
                message_label {
                    set_label: model.config.get_default_message(),
                },
                #[template_child]
                session_label {
                    #[track(model.updates.changed(Updates::input_mode()))]
                    set_visible: !model.updates.is_input(),
                },
                #[template_child]
                usernames_box {
                    #[track(
                        model.updates.changed(Updates::manual_user_mode())
                        || model.updates.changed(Updates::input_mode())
                    )]
                    set_sensitive: !model.updates.manual_user_mode && !model.updates.is_input(),
                    #[track(model.updates.changed(Updates::manual_user_mode()))]
                    set_visible: !model.updates.manual_user_mode,
                    connect_changed[
                        sender,
                        username_entry = ui.username_entry.clone(),
                        sessions_box = ui.sessions_box.clone(),
                        session_entry = ui.session_entry.clone(),
                    ] => move |this| sender.input(
                        Self::Input::UserChanged(
                            UserSessInfo::extract(this, &username_entry, &sessions_box, &session_entry)
                        )
                    ),
                },
                #[template_child]
                username_entry {
                    #[track(
                        model.updates.changed(Updates::manual_user_mode())
                        || model.updates.changed(Updates::input_mode())
                    )]
                    set_sensitive: model.updates.manual_user_mode && !model.updates.is_input(),
                    #[track(model.updates.changed(Updates::manual_user_mode()))]
                    set_visible: model.updates.manual_user_mode,
                },
                #[template_child]
                session_button,

                #[template_child]
                session_backdrop,

                #[template_child]
                session_menu,

                #[template_child]
                language_button,

                #[template_child]
                keyboard_button,

                #[template_child]
                keyboard_panel,

                #[template_child]
                layout_backdrop,

                #[template_child]
                layout_menu,

                #[template_child]
                sessions_box {
                    #[track(model.updates.changed(Updates::manual_sess_mode()))]
                    set_visible: !model.updates.manual_sess_mode,
                    #[track(model.updates.changed(Updates::active_session_id()))]
                    set_active_id: model.updates.active_session_id.as_deref(),
                },
                #[template_child]
                session_entry {
                    #[track(
                        model.updates.changed(Updates::manual_sess_mode())
                        || model.updates.changed(Updates::input_mode())
                    )]
                    set_visible: model.updates.manual_sess_mode && !model.updates.is_input(),
                },
                #[template_child]
                input_label {
                    set_visible: false,
                },
                #[template_child]
                secret_entry {
                    // Always visible, SilentSDDM-style password field. The
                    // greetd session is pre-created in init so the field is
                    // ready for typing as soon as the lock screen is dismissed.
                    #[track(
                        model.updates.changed(Updates::input_mode())
                        && model.updates.input_mode == InputMode::Secret
                    )]
                    grab_focus: (),
                    #[track(model.updates.changed(Updates::input()))]
                    set_text: &model.updates.input,
                    connect_activate[
                        sender,
                        usernames_box = ui.usernames_box.clone(),
                        username_entry = ui.username_entry.clone(),
                        sessions_box = ui.sessions_box.clone(),
                        session_entry = ui.session_entry.clone(),
                    ] => move |this| {
                        sender.input(Self::Input::Login {
                            input: this.text().to_string(),
                            info: UserSessInfo::extract(
                                &usernames_box, &username_entry, &sessions_box, &session_entry
                            ),
                        })
                    }
                },
                #[template_child]
                visible_entry {
                    #[track(model.updates.changed(Updates::input_mode()))]
                    set_visible: model.updates.input_mode == InputMode::Visible,
                    #[track(
                        model.updates.changed(Updates::input_mode())
                        && model.updates.input_mode == InputMode::Visible
                    )]
                    grab_focus: (),
                    #[track(model.updates.changed(Updates::input()))]
                    set_text: &model.updates.input,
                    connect_activate[
                        sender,
                        usernames_box = ui.usernames_box.clone(),
                        username_entry = ui.username_entry.clone(),
                        sessions_box = ui.sessions_box.clone(),
                        session_entry = ui.session_entry.clone(),
                    ] => move |this| {
                        sender.input(Self::Input::Login {
                            input: this.text().to_string(),
                            info: UserSessInfo::extract(
                                &usernames_box, &username_entry, &sessions_box, &session_entry
                            ),
                        })
                    }
                },
                #[template_child]
                user_toggle {
                    #[track(model.updates.changed(Updates::input_mode()))]
                    set_sensitive: !model.updates.is_input(),
                    connect_clicked => Self::Input::ToggleManualUser,
                },
                #[template_child]
                sess_toggle {
                    #[track(model.updates.changed(Updates::input_mode()))]
                    set_visible: !model.updates.is_input(),
                    connect_clicked => Self::Input::ToggleManualSess,
                },
                #[template_child]
                cancel_button {
                    #[track(model.updates.changed(Updates::input_mode()))]
                    set_visible: model.updates.is_input(),
                    connect_clicked => Self::Input::Cancel,
                },
                #[template_child]
                login_button {
                    #[track(
                        model.updates.changed(Updates::input_mode())
                        && !model.updates.is_input()
                    )]
                    grab_focus: (),
                    connect_clicked[
                        sender,
                        secret_entry = ui.secret_entry.clone(),
                        visible_entry = ui.visible_entry.clone(),
                        usernames_box = ui.usernames_box.clone(),
                        username_entry = ui.username_entry.clone(),
                        sessions_box = ui.sessions_box.clone(),
                        session_entry = ui.session_entry.clone(),
                    ] => move |_| {
                        sender.input(Self::Input::Login {
                            input: if secret_entry.is_visible() {
                                // This should correspond to `InputMode::Secret`.
                                secret_entry.text().to_string()
                            } else if EntryExt::is_visible(&visible_entry) {
                                // This should correspond to `InputMode::Visible`.
                                visible_entry.text().to_string()
                            } else {
                                // This should correspond to `InputMode::None`.
                                String::new()
                            },
                            info: UserSessInfo::extract(
                                &usernames_box, &username_entry, &sessions_box, &session_entry
                            ),
                        })
                    }
                },
                #[template_child]
                notif_info {
                    #[track(model.updates.changed(Updates::notif_msg()))]
                    set_reveal_child: model.updates.notif_msg.is_some(),
                },
                #[template_child]
                notif_label {
                    #[track(model.updates.changed(Updates::notif_msg()))]
                    set_label: model.updates.notif_msg.as_ref().unwrap_or(&"".to_string()),
                },
                #[template_child]
                reboot_button { connect_clicked => Self::Input::Reboot },
                #[template_child]
                poweroff_button { connect_clicked => Self::Input::PowerOff },
            }
        }
    }

    fn post_view() {
        if model.updates.changed(Updates::monitor()) {
            if let Some(monitor) = &model.updates.monitor {
                widgets.window.fullscreen_on_monitor(monitor);
                // For some reason, the GTK settings are reset when changing monitors, so re-apply them.
                setup_settings(self, &widgets.window);
            }
        }
    }

    /// Initialize the greeter.
    async fn init(
        input: Self::Init,
        root: Self::Root,
        sender: AsyncComponentSender<Self>,
    ) -> AsyncComponentParts<Self> {
        let mut model = Self::new(&input.config_path, input.demo).await;
        let widgets = view_output!();

        let clock_pos = &model.config.widget.clock;

        widgets.ui.clock_frame.set_halign(clock_pos.halign);
        widgets.ui.clock_frame.set_valign(clock_pos.valign);

        // Make the notification bar permanently visible, since it was made invisible during init.
        // The actual visuals are controlled by `InfoBar::set_revealed`.
        widgets.ui.notif_info.set_visible(true);

        // Lock screen: show it on startup; any key or click reveals the login layer.
        widgets.ui.lock_revealer.set_reveal_child(true);
        widgets.ui.login_revealer.set_reveal_child(false);
        widgets.ui.date_label.set_label(
            &chrono::Local::now()
                .format("%A, %B %d, %Y")
                .to_string(),
        );

        // Dynamic Gaussian blur layer (SilentSDDM MultiEffect blurMax).
        let blur_texture = Texture::from_filename("/etc/regreet/assets/smoky.jpg").ok();
        widgets.ui.blur_layer.set_texture(blur_texture);
        let blur_radius = std::rc::Rc::new(std::cell::Cell::new(32.0_f64));
        widgets.ui.blur_layer.set_radius(32.0);

        let key_controller = gtk::EventControllerKey::new();
        {
            let lock = widgets.ui.lock_revealer.clone();
            let login = widgets.ui.login_revealer.clone();
            let secret = widgets.ui.secret_entry.clone();
            let blur = widgets.ui.blur_layer.clone();
            let radius = blur_radius.clone();
            let container = widgets.ui.login_container.clone();
            key_controller.connect_key_pressed(move |_, keyval, _, _| {
                if lock.reveals_child() {
                    reveal_login(&lock, &login, &secret, &blur, &radius, &container);
                    gtk::glib::Propagation::Stop
                } else if keyval == gtk::gdk::Key::Escape && login.reveals_child() {
                    hide_login(&lock, &login, &secret, &blur, &radius, &container);
                    gtk::glib::Propagation::Stop
                } else {
                    gtk::glib::Propagation::Proceed
                }
            });
        }
        root.add_controller(key_controller);

        let click = gtk::GestureClick::new();
        {
            let lock = widgets.ui.lock_revealer.clone();
            let login = widgets.ui.login_revealer.clone();
            let secret = widgets.ui.secret_entry.clone();
            let blur = widgets.ui.blur_layer.clone();
            let radius = blur_radius.clone();
            let container = widgets.ui.login_container.clone();
            click.connect_pressed(move |_, _, _, _| {
                reveal_login(&lock, &login, &secret, &blur, &radius, &container);
            });
        }
        widgets.ui.lock_screen.add_controller(click);

        // cfg directives don't work inside Relm4 view! macro.
        widgets
            .ui
            .background
            .set_content_fit(match model.config.get_background_fit() {
                BgFit::Fill => gtk::ContentFit::Fill,
                BgFit::Contain => gtk::ContentFit::Contain,
                BgFit::Cover => gtk::ContentFit::Cover,
                BgFit::ScaleDown => gtk::ContentFit::ScaleDown,
            });

        // Cancel any previous session, just in case someone started one.
        if let Err(err) = model.greetd_client.lock().await.cancel_session().await {
            warn!("Couldn't cancel greetd session: {err}");
        };

        model.choose_monitor(widgets.ui.display().name().as_str(), &sender);
        // SilentSDDM places the lock screen clock/message at height/10 from the edges.
        let lock_margin = model
            .updates
            .monitor
            .as_ref()
            .map(|monitor| monitor.geometry().height() / 10)
            .unwrap_or(144);
        widgets.ui.clock_frame.set_margin_top(lock_margin);
        widgets.ui.press_key_label.set_margin_bottom(lock_margin);
        if let Some(monitor) = &model.updates.monitor {
            // The window needs to be manually fullscreened, since the monitor is `None` at widget
            // init.
            root.fullscreen_on_monitor(monitor);
        } else {
            // Couldn't choose a monitor, so let the compositor choose it for us.
            root.fullscreen();
        }

        // For some reason, the GTK settings are reset when changing monitors, so apply them after
        // full-screening.
        setup_settings(&model, &root);
        setup_users_sessions(&model, &widgets);
        setup_keyboard(&widgets);
        widgets.ui.reboot_button.set_focus_on_click(false);
        widgets.ui.poweroff_button.set_focus_on_click(false);
        setup_background(&model, &widgets).await;

        // Build the multi-user avatar selector (current avatar + other users).
        setup_user_selector(&model, &widgets);

        // Pre-create the greetd session for the initial user so the password
        // prompt is already active when the login layer is revealed.
        let info = UserSessInfo::extract(
            &widgets.ui.usernames_box,
            &widgets.ui.username_entry,
            &widgets.ui.sessions_box,
            &widgets.ui.session_entry,
        );
        sender.input(Self::Input::Login {
            input: String::new(),
            info,
        });

        if input.css_path.exists() {
            debug!("Loading custom CSS from file: {}", input.css_path.display());
            let provider = gtk::CssProvider::new();
            provider.load_from_path(input.css_path);
            gtk::style_context_add_provider_for_display(
                &widgets.ui.display(),
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        };

        // Set the default behaviour of pressing the Return key to act like the login button.
        root.set_default_widget(Some(&widgets.ui.login_button));

        if let Some(user) = model.cache.get_last_user() {
            if model.config.skip_selection() && model.cache.has_last_session(user) {
                debug!("Skipping user & session selection and using those from the cache");
                // Queue up a login event after the Self::Input::UserChanged that will be fired by
                // setup_users_sessions (as sender.input queues). This way we avoid any race
                // conditions. Use cached values directly instead of extracting from widgets.
                let user = user.to_string();
                let last_session = model.cache.get_last_session(&user).unwrap().to_string();
                sender.input(Self::Input::Login {
                    input: String::new(),
                    info: UserSessInfo {
                        user_id: Some(user.into()),
                        user_text: GString::new(),
                        sess_id: Some(last_session.into()),
                        sess_text: GString::new(),
                    },
                });
            }
        }

        // Set window visible after all the setup is done.
        root.set_visible(true);
        // Restore the intended initial focus.
        widgets.ui.login_button.grab_focus();

        AsyncComponentParts { model, widgets }
    }

    async fn update(
        &mut self,
        msg: Self::Input,
        sender: AsyncComponentSender<Self>,
        _root: &Self::Root,
    ) {
        debug!("Got input message: {msg:?}");

        // Reset the tracker for update changes.
        self.updates.reset();

        match msg {
            Self::Input::Login { input, info } => {
                self.sess_info = Some(info);
                self.login_click_handler(&sender, input).await
            }
            Self::Input::Cancel => self.cancel_click_handler().await,
            Self::Input::UserChanged(info) => {
                self.sess_info = Some(info);
                self.user_change_handler();
            }
            Self::Input::ToggleManualUser => self
                .updates
                .set_manual_user_mode(!self.updates.manual_user_mode),
            Self::Input::ToggleManualSess => self
                .updates
                .set_manual_sess_mode(!self.updates.manual_sess_mode),
            Self::Input::Reboot => self.reboot_click_handler(&sender),
            Self::Input::PowerOff => self.poweroff_click_handler(&sender),
        }
    }

    /// Perform the requested changes when a background task sends a message.
    async fn update_cmd(
        &mut self,
        msg: Self::CommandOutput,
        sender: AsyncComponentSender<Self>,
        _root: &Self::Root,
    ) {
        debug!("Got command message: {msg:?}");

        // Reset the tracker for update changes.
        self.updates.reset();

        match msg {
            Self::CommandOutput::ClearNotif(version) => {
                if self.updates.notif_ver == version {
                    self.updates.set_notif_msg(None);
                }
            }
            Self::CommandOutput::HandleGreetdResponse(response) => {
                self.handle_greetd_response(&sender, response).await
            }
            Self::CommandOutput::MonitorRemoved(display_name) => {
                self.choose_monitor(display_name.as_str(), &sender)
            }
        };
    }
}
