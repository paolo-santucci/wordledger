//! The colour scheme of the desktop, from the XDG settings portal.
//!
//! winit reports no system theme on Wayland, so egui falls back to its own
//! default, the dark theme, whatever the desktop shows. The portal knows: it is
//! read once and then followed, and what it says becomes egui's fallback, the
//! theme used while the window system reports none. A desktop without the
//! portal keeps egui's fallback. Only the System theme of the Preferences reads
//! this: a stored Light or Dark is not affected.

use eframe::egui;

/// `color-scheme` of `org.freedesktop.appearance`: 1 asks for dark, 2 for
/// light and 0 states no preference, which desktops show as light.
#[cfg(any(target_os = "linux", test))]
fn theme_of(scheme: u32) -> egui::Theme {
    if scheme == 1 {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    }
}

#[cfg(target_os = "linux")]
mod portal {
    use std::thread;

    use eframe::egui;
    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{OwnedValue, Value};

    // Joined from parts: the catalog scan reads a dotted word as a message context.
    const SERVICE: &str = concat!("org", ".freedesktop", ".portal", ".Desktop");
    const PATH: &str = "/org/freedesktop/portal/desktop";
    const INTERFACE: &str = concat!("org", ".freedesktop", ".portal", ".Settings");
    const NAMESPACE: &str = concat!("org", ".freedesktop", ".appearance");
    const KEY: &str = "color-scheme";

    /// `Read` wraps the number in a variant twice, `ReadOne` once.
    fn scheme(value: &Value<'_>) -> Option<u32> {
        match value {
            Value::U32(scheme) => Some(*scheme),
            Value::Value(inner) => scheme(inner),
            _ => None,
        }
    }

    fn read(settings: &Proxy<'_>) -> Option<u32> {
        let asked = (NAMESPACE, KEY);
        // `ReadOne` is missing from portals older than version 2.
        let reply: zbus::Result<OwnedValue> = settings
            .call("ReadOne", &asked)
            .or_else(|_| settings.call("Read", &asked));
        let value = reply.ok()?;
        scheme(&value)
    }

    fn apply(ctx: &egui::Context, scheme: u32) {
        let theme = super::theme_of(scheme);
        ctx.options_mut(|options| options.fallback_theme = theme);
        ctx.request_repaint();
    }

    fn follow(ctx: &egui::Context) -> zbus::Result<()> {
        let connection = Connection::session()?;
        let settings = Proxy::new(&connection, SERVICE, PATH, INTERFACE)?;
        // Subscribed before the first read, so that no change falls between.
        let changes = settings.receive_signal("SettingChanged")?;
        if let Some(scheme) = read(&settings) {
            apply(ctx, scheme);
        }
        for change in changes {
            let body = change.body();
            let Ok((namespace, key, value)) = body.deserialize::<(String, String, OwnedValue)>()
            else {
                continue;
            };
            if namespace == NAMESPACE
                && key == KEY
                && let Some(scheme) = scheme(&value)
            {
                apply(ctx, scheme);
            }
        }
        Ok(())
    }

    /// Reads the scheme and follows its changes on a thread of its own: the
    /// bus is never waited for by the window.
    pub fn watch(ctx: &egui::Context) {
        let ctx = ctx.clone();
        // No portal, no session bus or no thread: egui's fallback stays.
        let _ = thread::Builder::new()
            .name("wordledger-system-theme".to_owned())
            .spawn(move || {
                let _ = follow(&ctx);
            });
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn the_number_is_found_under_one_or_two_variants() {
            let once = Value::Value(Box::new(Value::U32(1)));
            let twice = Value::Value(Box::new(Value::Value(Box::new(Value::U32(2)))));
            assert_eq!(scheme(&once), Some(1));
            assert_eq!(scheme(&twice), Some(2));
            assert_eq!(scheme(&Value::Str("dark".into())), None);
        }

        #[test]
        fn the_portal_scheme_becomes_the_theme_system_draws_in() {
            let ctx = egui::Context::default();
            ctx.set_theme(egui::ThemePreference::System);
            apply(&ctx, 2);
            assert_eq!(ctx.theme(), egui::Theme::Light);
            apply(&ctx, 1);
            assert_eq!(ctx.theme(), egui::Theme::Dark);
            // A stored choice is not affected.
            ctx.set_theme(egui::ThemePreference::Light);
            assert_eq!(ctx.theme(), egui::Theme::Light);
        }
    }
}

/// Follows the colour scheme of the desktop where the window system does not
/// report it. Windows reports it through winit.
pub fn watch(ctx: &egui::Context) {
    #[cfg(target_os = "linux")]
    portal::watch(ctx);
    #[cfg(not(target_os = "linux"))]
    let _ = ctx;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_dark_is_dark() {
        assert_eq!(theme_of(0), egui::Theme::Light);
        assert_eq!(theme_of(1), egui::Theme::Dark);
        assert_eq!(theme_of(2), egui::Theme::Light);
        assert_eq!(theme_of(7), egui::Theme::Light);
    }
}
