use gpui_kit::{
    App,
    component::{Theme, ThemeMode},
};

#[cfg(target_os = "linux")]
use {gpui_kit::SharedString, std::rc::Rc};

/// Apply the same theme and installed font choices to production and rendered
/// acceptance tests before any application content is laid out.
pub fn use_dark_theme(cx: &mut App) {
    select_installed_fonts(cx);
    Theme::change(ThemeMode::Dark, None, cx);
}

#[cfg(target_os = "linux")]
fn select_installed_fonts(cx: &mut App) {
    // GPUI maps .SystemUIFont to a family many Linux desktops do not ship.
    // Naming a known family before the first layout avoids repeated fallback
    // lookups. The bundled theme auto-resolution remains the fallback for
    // machines with none of these common families.
    let installed = cx.text_system().all_font_names();
    let Some(family) = first_installed(&installed, &["Noto Sans", "DejaVu Sans", "Liberation Sans"]) else {
        return;
    };
    let mono = first_installed(
        &installed,
        &["Noto Sans Mono", "DejaVu Sans Mono", "Liberation Mono"],
    )
    .unwrap_or_else(|| family.clone());
    Theme::update(cx, |theme| {
        theme.font_family = family.clone();
        theme.mono_font_family = mono.clone();
        for config in [&mut theme.light_theme, &mut theme.dark_theme] {
            let config = Rc::make_mut(config);
            config.font_family = Some(family.clone());
            config.mono_font_family = Some(mono.clone());
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn select_installed_fonts(_cx: &mut App) {}

#[cfg(target_os = "linux")]
fn first_installed(installed: &[String], candidates: &[&str]) -> Option<SharedString> {
    for candidate in candidates {
        // GPUI promises a sorted, de-duplicated name list.
        if installed
            .binary_search_by(|name| name.as_str().cmp(candidate))
            .is_ok()
        {
            return Some((*candidate).into());
        }
    }
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn font_selection_is_exact_ordered_and_tolerates_missing_families() {
        let installed = [
            "DejaVu Sans".to_string(),
            "Liberation Sans".to_string(),
            "Noto Sans CJK TC".to_string(),
        ];
        assert_eq!(
            first_installed(&installed, &["Noto Sans", "DejaVu Sans"]).as_deref(),
            Some("DejaVu Sans")
        );
        assert_eq!(first_installed(&installed, &["Noto Sans", "Ubuntu Sans"]), None);
    }
}
