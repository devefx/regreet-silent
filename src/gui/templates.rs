// SPDX-FileCopyrightText: 2022 The ReGreet Authors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Templates for various GUI components
#![allow(dead_code)] // Silence dead code warnings for UI code that isn't dead

use gettextrs::gettext;
use gtk::prelude::*;
use relm4::{RelmWidgetExt, WidgetTemplate, gtk};

use super::component::BlurBackground;

/// Button that ends the greeter (eg. Reboot)
#[relm4::widget_template(pub)]
impl WidgetTemplate for EndButton {
    view! {
        gtk::Button {
            set_focusable: true,
            add_css_class: "destructive-action",
        }
    }
}

/// Label for an entry/combo box
#[relm4::widget_template(pub)]
impl WidgetTemplate for EntryLabel {
    view! {
        gtk::Label {
            set_width_request: 100,
            set_xalign: 1.0,
        }
    }
}

/// Main UI of the greeter
#[relm4::widget_template(pub)]
impl WidgetTemplate for Ui {
    view! {
        gtk::Overlay {
            /// Background image/video
            #[name = "background"]
            gtk::Picture {
                add_css_class: "background-picture",
                set_hexpand: true,
                set_vexpand: true,
            },

            /// Blurred background that fades out over 400ms on unlock.
            #[name = "blur_layer"]
            add_overlay = &BlurBackground {
                add_css_class: "background-blur",
                set_hexpand: true,
                set_vexpand: true,
                set_can_target: false,
            },

            /// SilentSDDM-style lock screen (big clock + date + "Press any key")
            #[name = "lock_revealer"]
            add_overlay = &gtk::Revealer {
                set_transition_type: gtk::RevealerTransitionType::Crossfade,
                set_transition_duration: 150,
                set_reveal_child: true,
                set_hexpand: true,
                set_vexpand: true,

                #[name = "lock_screen"]
                gtk::Box {
                add_css_class: "lock-screen",
                set_orientation: gtk::Orientation::Vertical,
                set_halign: gtk::Align::Fill,
                set_valign: gtk::Align::Fill,
                set_hexpand: true,
                set_vexpand: true,

                #[name = "clock_frame"]
                gtk::Frame {
                    add_css_class: "background",
                    add_css_class: "widget-clock",
                    set_halign: gtk::Align::Center,
                    set_valign: gtk::Align::Start,
                    set_margin_top: 144,
                    inline_css: "
                        border: none;
                        background: transparent;
                    ",
                },

                #[name = "date_label"]
                gtk::Label {
                    add_css_class: "date-label",
                    set_halign: gtk::Align::Center,
                    set_margin_top: 4,
                },

                gtk::Box {
                    set_vexpand: true,
                },

                #[name = "press_key_label"]
                gtk::Label {
                    add_css_class: "press-key-label",
                    set_label: "Press any key",
                    set_halign: gtk::Align::Center,
                    set_valign: gtk::Align::End,
                    set_margin_bottom: 144,
                },
                },
                },

            /// SilentSDDM-style login screen
            #[name = "login_revealer"]
            add_overlay = &gtk::Revealer {
                set_transition_type: gtk::RevealerTransitionType::Crossfade,
                set_transition_duration: 150,
                set_reveal_child: false,
                set_hexpand: true,
                set_vexpand: true,

                #[name = "login_layer"]
                gtk::Overlay {
                add_css_class: "login-layer",
                set_hexpand: true,
                set_vexpand: true,

                #[name = "login_container"]
                gtk::Box {
                    add_css_class: "login-container",
                    set_orientation: gtk::Orientation::Vertical,
                    set_halign: gtk::Align::Center,
                    set_valign: gtk::Align::Center,
                    set_spacing: 10,

                    /// Horizontal user selector (current avatar + other users when expanded).
                    #[name = "user_selector"]
                    gtk::Fixed {
                        add_css_class: "user-selector",
                        set_width_request: 600,
                        set_height_request: 120,
                        set_halign: gtk::Align::Center,
                        set_valign: gtk::Align::Center,
                    },

                    #[name = "usernames_box"]
                    gtk::ComboBoxText {
                        add_css_class: "username-box",
                        set_halign: gtk::Align::Center,
                    },

                    gtk::Box {
                        add_css_class: "password-row",
                        set_orientation: gtk::Orientation::Horizontal,
                        set_halign: gtk::Align::Center,
                        set_spacing: 5,

                        #[name = "secret_entry"]
                        gtk::PasswordEntry {
                            add_css_class: "password-entry",
                            set_show_peek_icon: false,
                            set_placeholder_text: Some("Password"),
                            set_width_request: 200,
                            set_height_request: 36,
                        },

                        #[name = "visible_entry"]
                        gtk::Entry {
                            add_css_class: "password-entry",
                            set_visible: false,
                            set_placeholder_text: Some("Password"),
                            set_width_request: 200,
                            set_height_request: 36,
                        },

                        #[name = "login_button"]
                        gtk::Button {
                            add_css_class: "login-button",
                            set_label: "→",
                            set_tooltip_text: Some("Login"),
                        },
                    },

                    #[name = "input_label"]
                    gtk::Label {
                        add_css_class: "input-label",
                        set_visible: false,
                    },

                    #[name = "message_label"]
                    gtk::Label {
                        add_css_class: "message",
                        set_visible: false,
                    },

                    /// Fixed-height slot so error messages never shift the login area.
                    gtk::Box {
                        add_css_class: "notif-slot",
                        set_orientation: gtk::Orientation::Vertical,
                        set_height_request: 22,

                        #[name = "notif_info"]
                        gtk::Revealer {
                            add_css_class: "notif",
                            set_transition_type: gtk::RevealerTransitionType::Crossfade,
                            set_transition_duration: 150,
                            set_reveal_child: false,

                            #[name = "notif_label"]
                            gtk::Label {
                                add_css_class: "notif-label",
                                set_halign: gtk::Align::Center,
                                set_valign: gtk::Align::Center,
                            },
                        },
                    },

                    /// Hidden legacy controls kept for model bindings
                    #[name = "hidden_controls"]
                    gtk::Box {
                        set_visible: false,
                        set_halign: gtk::Align::Center,
                        set_spacing: 4,

                        #[name = "session_label"]
                        gtk::Label {
                            set_label: "Session:",
                        },
                        #[name = "sessions_box"]
                        gtk::ComboBoxText {},
                        #[name = "username_entry"]
                        gtk::Entry {},
                        #[name = "session_entry"]
                        gtk::Entry {},
                        #[name = "user_toggle"]
                        gtk::ToggleButton {},
                        #[name = "sess_toggle"]
                        gtk::ToggleButton {},
                        #[name = "cancel_button"]
                        gtk::Button {
                            set_label: "Cancel",
                        },
                    },
                },

                /// Bottom-left session selector (SilentSDDM default layout)
                add_overlay = &gtk::Box {
                    add_css_class: "session-area",
                    set_orientation: gtk::Orientation::Horizontal,
                    set_halign: gtk::Align::Start,
                    set_valign: gtk::Align::End,
                    set_margin_start: 50,
                    set_margin_bottom: 50,

                    #[name = "session_button"]
                    gtk::Button {
                        add_css_class: "session-box",
                        set_has_frame: false,
                        set_tooltip_text: Some("Change session"),
                        set_valign: gtk::Align::Center,
                    },
                },

                /// Click-catcher behind the session panel; closes it on outside click.
                #[name = "session_backdrop"]
                add_overlay = &gtk::Box {
                    add_css_class: "session-backdrop",
                    set_hexpand: true,
                    set_vexpand: true,
                    set_visible: false,
                },

                /// Session popup panel shown above the bottom-left button.
                #[name = "session_menu"]
                add_overlay = &gtk::Box {
                    add_css_class: "session-menu",
                    set_width_request: 200,
                    set_orientation: gtk::Orientation::Vertical,
                    set_halign: gtk::Align::Start,
                    set_valign: gtk::Align::End,
                    set_margin_start: 50,
                    set_margin_bottom: 85,
                    set_visible: false,
                },

                /// Bottom-right menu: language/keyboard icons + power buttons
                add_overlay = &gtk::Box {
                    add_css_class: "menu-area",
                    set_orientation: gtk::Orientation::Horizontal,
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    set_spacing: 10,
                    set_margin_end: 50,
                    set_margin_bottom: 50,

                    #[name = "language_button"]
                    gtk::Button {
                        add_css_class: "icon-button",
                        add_css_class: "icon-language",
                        set_tooltip_text: Some("Change keyboard layout"),
                    },

                    #[name = "keyboard_button"]
                    gtk::Button {
                        add_css_class: "icon-button",
                        add_css_class: "icon-keyboard",
                        set_tooltip_text: Some("Toggle virtual keyboard"),
                    },

                    #[name = "reboot_button"]
                    gtk::Button {
                        add_css_class: "power-button",
                        add_css_class: "reboot",
                        set_label: "Reboot",
                        set_tooltip_text: Some("Reboot"),
                    },

                    #[name = "poweroff_button"]
                    gtk::Button {
                        add_css_class: "power-button",
                        add_css_class: "poweroff",
                        set_label: "Power Off",
                        set_tooltip_text: Some("Power Off"),
                    },
                },

                /// On-screen virtual keyboard (toggled by the keyboard button).
                #[name = "keyboard_panel"]
                add_overlay = &gtk::Box {
                    add_css_class: "keyboard-panel",
                    set_width_request: 600,
                    set_orientation: gtk::Orientation::Vertical,
                    set_halign: gtk::Align::Center,
                    set_valign: gtk::Align::End,
                    set_margin_bottom: 90,
                    set_visible: false,
                },

                /// Click-catcher behind the layout panel.
                #[name = "layout_backdrop"]
                add_overlay = &gtk::Box {
                    add_css_class: "layout-backdrop",
                    set_hexpand: true,
                    set_vexpand: true,
                    set_visible: false,
                },

                /// Keyboard layout popup panel above the language button.
                #[name = "layout_menu"]
                add_overlay = &gtk::Box {
                    add_css_class: "layout-menu",
                    set_width_request: 180,
                    set_orientation: gtk::Orientation::Vertical,
                    set_halign: gtk::Align::End,
                    set_valign: gtk::Align::End,
                    set_margin_end: 95,
                    set_margin_bottom: 85,
                    set_visible: false,
                },
                },
            },
        }
    }
}
