use log::{Level, LevelFilter, Log, Metadata, Record};

const TEXT_SYSTEM_TARGET: &str = "gpui::text_system";
const INTENTIONAL_PROBE_FAMILY: &str = "gpui-kit-font-that-is-not-installed";

struct DesktopLogger {
    inner: pretty_env_logger::env_logger::Logger,
}

impl Log for DesktopLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        self.inner.enabled(metadata)
    }

    fn log(&self, record: &Record<'_>) {
        if !self.inner.enabled(record.metadata()) || is_intentional_font_probe(record) {
            return;
        }
        self.inner.log(record);
    }

    fn flush(&self) {
        self.inner.flush();
    }
}

/// Install the normal env-configurable logger, preserving every diagnostic
/// except gpui-kit 1.2.0's deliberately missing mono-font comparison probe.
/// Real missing-family reports, including generic `monospace`, remain visible.
pub fn init() {
    let mut builder = pretty_env_logger::formatted_builder();
    builder.filter_level(LevelFilter::Warn).parse_default_env();
    let logger = DesktopLogger {
        inner: builder.build(),
    };
    let max_level = logger.inner.filter();
    log::set_boxed_logger(Box::new(logger)).expect("install the desktop logger once");
    log::set_max_level(max_level);
}

fn is_intentional_font_probe(record: &Record<'_>) -> bool {
    record.level() == Level::Warn
        && record.target() == TEXT_SYSTEM_TARGET
        && is_intentional_font_probe_message(record.target(), &record.args().to_string())
}

fn is_intentional_font_probe_message(target: &str, message: &str) -> bool {
    target == TEXT_SYSTEM_TARGET && message.contains(&format!("family: \"{INTENTIONAL_PROBE_FAMILY}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_probe_is_omitted() {
        assert!(is_intentional_font_probe_message(
            TEXT_SYSTEM_TARGET,
            "failed to load font Font { family: \"gpui-kit-font-that-is-not-installed\" }",
        ));
        assert!(!is_intentional_font_probe_message(
            TEXT_SYSTEM_TARGET,
            "failed to load font Font { family: \"monospace\" }",
        ));
        assert!(!is_intentional_font_probe_message(
            TEXT_SYSTEM_TARGET,
            "failed to load font Font { family: \"Some Actually Missing Font\" }",
        ));
        assert!(!is_intentional_font_probe_message(
            "another::module",
            "failed to load font Font { family: \"gpui-kit-font-that-is-not-installed\" }",
        ));
    }
}
