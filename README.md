# regreet-silent

A [ReGreet](https://github.com/rharish101/ReGreet) fork restyled after the
[SilentSDDM](https://github.com/uiriansan/SilentSDDM) `default` theme for
[greetd](https://sr.ht/~kennylevinsen/greetd/).

![Login screen](docs/preview-login.png)

![Lock screen](docs/preview-lock.png)

## Features

- SilentSDDM-style lock screen: large clock, date, enter icon and "Press any key"
- Centered circular avatar (reads `~/.face` or AccountsService), username
- Translucent rounded password field with password icon and arrow login button
- Bottom-left session selector; bottom-right language/keyboard/power icons
- SilentSDDM default `smoky.jpg` background and blurred lock background
- Red Hat Display font
- AccountsService users with a `/etc/passwd` fallback when AccountsService is unavailable
- Runs under greetd + cage (Wayland)

## Configuration

ReGreet reads `/etc/greetd/regreet.toml` and `/etc/greetd/regreet.css` by default.
The restyled assets (backgrounds, icons, fonts) are expected under
`/etc/regreet/assets`.

Example `regreet.toml`:

```toml
[appearance]
greeting_msg = ""

[GTK]
application_prefer_dark_theme = true
cursor_theme_name = "Bibata-Modern-Ice"
font_name = "Red Hat Display 16"
icon_theme_name = "Papirus-Dark"
theme_name = "Adwaita-dark"

[commands]
reboot = ["systemctl", "reboot"]
poweroff = ["systemctl", "poweroff"]

[widget.clock]
format = "%H:%M"
resolution = "1s"
valign = "top"
halign = "center"
locale = "en_US"
```

The CSS in the NixOS configuration below paints the backgrounds/icons from
`/etc/regreet/assets` and styles the lock/login layers.

### NixOS

Use this repository as a `flake = false` input and override `pkgs.regreet`:

```nix
{
  inputs.regreet-silent = {
    url = "github:devefx/regreet-silent";
    flake = false;
  };

  # In your NixOS configuration:
  # - install the fonts from ${regreet-silent}/assets/fonts
  # - install ${regreet-silent}/assets at /etc/regreet/assets
  # - install regreet.toml and regreet.css at /etc/greetd/
  # - run:
  #   ${pkgs.dbus}/bin/dbus-run-session
  #   ${pkgs.coreutils}/bin/env SESSION_DIRS=... \
  #   ${pkgs.cage}/bin/cage -s -d -m last -- \
  #   ${regreet}/bin/regreet --config /etc/greetd/regreet.toml \
  #                          --style /etc/greetd/regreet.css
}
```

Build `regreet` from this source with:

```nix
pkgs.regreet.overrideAttrs (old: {
  src = inputs.regreet-silent;
  cargoDeps = pkgs.rustPlatform.importCargoLock {
    lockFile = "${inputs.regreet-silent}/Cargo.lock";
  };
})
```

## Build

Requires Rust (edition 2024), GTK 4.16+, glycin, fontconfig, and pkg-config.

```bash
cargo build --release
./target/release/regreet --demo --config /path/to/regreet.toml --style /path/to/regreet.css
```

## Credits & License

- Based on [ReGreet](https://github.com/rharish101/ReGreet), licensed under
  GPL-3.0-or-later.
- Visual style, backgrounds, icons and Red Hat Display fonts come from
  [SilentSDDM](https://github.com/uiriansan/SilentSDDM). The fonts are under
  the SIL Open Font License (see `assets/fonts/OFL.txt`).
- This project is not affiliated with the ReGreet or SilentSDDM upstream projects.
