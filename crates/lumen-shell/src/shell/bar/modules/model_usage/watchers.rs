use std::sync::Arc;

use lumen_config::schemas::modules::ModelUsageConfig;
use lumen_model_usage::{
    ModelUsageService, ModelUsageStatus, ProviderEntry, ProviderKind, UsageSnapshot,
};
use lumen_widgets::{prelude::BarButtonSegment, watch};
use relm4::ComponentSender;

use super::{ModelUsageCmd, ModelUsageModule};

const WARNING_THRESHOLD: f64 = 25.0;
const CRITICAL_THRESHOLD: f64 = 10.0;

pub(super) fn spawn_watchers(
    sender: &ComponentSender<ModelUsageModule>,
    config: &ModelUsageConfig,
    model_usage: &Arc<ModelUsageService>,
) {
    spawn_usage_watcher(sender, config, model_usage);
    spawn_config_watcher(sender, config, model_usage);
}

/// Mirrors the service's snapshot into the bar button label and status class.
fn spawn_usage_watcher(
    sender: &ComponentSender<ModelUsageModule>,
    config: &ModelUsageConfig,
    model_usage: &Arc<ModelUsageService>,
) {
    let usage_prop = model_usage.usage.clone();
    let status_prop = model_usage.status.clone();
    let provider_icons = config.provider_icons.clone();
    // Without icons the chips lose provider identity, so icon-less display
    // always falls back to the classic named label.
    let icon_show = config.icon_show.clone();

    watch!(
        sender,
        [
            usage_prop.watch(),
            status_prop.watch(),
            provider_icons.watch(),
            icon_show.watch()
        ],
        |out| {
            let Some(snapshot) = usage_prop.get() else {
                let _ = out.send(ModelUsageCmd::Update {
                    label: String::from("Models --"),
                    segments: Vec::new(),
                    class: None,
                });
                return;
            };

            let _ = out.send(summarize(
                &snapshot,
                &status_prop.get(),
                provider_icons.get() && icon_show.get(),
            ));
        }
    );
}

/// Pushes runtime config changes into the service.
fn spawn_config_watcher(
    sender: &ComponentSender<ModelUsageModule>,
    config: &ModelUsageConfig,
    model_usage: &Arc<ModelUsageService>,
) {
    let claude_enabled = config.claude_enabled.clone();
    let codex_enabled = config.codex_enabled.clone();
    let kimi_enabled = config.kimi_enabled.clone();
    let refresh_interval = config.refresh_interval_seconds.clone();
    let service = model_usage.clone();
    let mut last = (
        claude_enabled.get(),
        codex_enabled.get(),
        kimi_enabled.get(),
        refresh_interval.get(),
    );

    watch!(
        sender,
        [
            claude_enabled.watch(),
            codex_enabled.watch(),
            kimi_enabled.watch(),
            refresh_interval.watch()
        ],
        |_out| {
            let current = (
                claude_enabled.get(),
                codex_enabled.get(),
                kimi_enabled.get(),
                refresh_interval.get(),
            );
            if current == last {
                return;
            }
            if (current.0, current.1, current.2) != (last.0, last.1, last.2) {
                let mut providers = Vec::new();
                if current.0 {
                    providers.push(lumen_model_usage::ProviderKind::Claude);
                }
                if current.1 {
                    providers.push(lumen_model_usage::ProviderKind::Codex);
                }
                if current.2 {
                    providers.push(lumen_model_usage::ProviderKind::Kimi);
                }
                service.set_providers(providers);
            }
            if current.3 != last.3 {
                service.set_poll_interval(std::time::Duration::from_secs(u64::from(current.3)));
            }
            last = current;
        }
    );
}

fn summarize(
    snapshot: &UsageSnapshot,
    status: &ModelUsageStatus,
    provider_icons: bool,
) -> ModelUsageCmd {
    let parts: Vec<String> = snapshot
        .providers
        .iter()
        .filter_map(provider_summary)
        .collect();

    if parts.is_empty() {
        let label = match status {
            ModelUsageStatus::Loading => String::from("Models --"),
            _ => String::from("Models offline"),
        };
        return ModelUsageCmd::Update {
            label,
            segments: Vec::new(),
            class: Some("offline"),
        };
    }

    let min_remaining = snapshot
        .providers
        .iter()
        .filter_map(|entry| entry.result.as_ref().ok())
        .filter_map(lumen_model_usage::ProviderUsage::min_remaining_percent)
        .min_by(f64::total_cmp);

    let segments = if provider_icons {
        snapshot
            .providers
            .iter()
            .filter_map(provider_segment)
            .collect()
    } else {
        Vec::new()
    };

    ModelUsageCmd::Update {
        label: parts.join(" · "),
        segments,
        class: Some(status_class(min_remaining)),
    }
}

fn provider_summary(entry: &ProviderEntry) -> Option<String> {
    let usage = entry.result.as_ref().ok()?;
    let remaining = usage.min_remaining_percent()?;
    Some(format!("{} {:.0}%", entry.kind.display_name(), remaining))
}

/// Brand icon standing in for the provider name when `provider-icons` is on.
///
/// Codex uses the Tabler OpenAI knot: simple-icons dropped all OpenAI marks
/// over trademark concerns.
fn provider_icon(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Claude => "si-claude-symbolic",
        ProviderKind::Codex => "tb-brand-openai-symbolic",
        ProviderKind::Kimi => "si-kimi-symbolic",
    }
}

fn provider_segment(entry: &ProviderEntry) -> Option<BarButtonSegment> {
    let usage = entry.result.as_ref().ok()?;
    let remaining = usage.min_remaining_percent()?;
    Some(BarButtonSegment {
        icon_name: String::from(provider_icon(entry.kind)),
        css_class: String::from(entry.kind.id()),
        text: format!("{remaining:.0}%"),
    })
}

fn status_class(min_remaining: Option<f64>) -> &'static str {
    match min_remaining {
        Some(pct) if pct <= CRITICAL_THRESHOLD => "critical",
        Some(pct) if pct <= WARNING_THRESHOLD => "warning",
        _ => "ok",
    }
}

#[cfg(test)]
mod tests {
    use chrono::Utc;
    use lumen_model_usage::{ModelUsageErrorKind, ProviderUsage, UsageWindow, WindowKind};

    use super::*;

    #[test]
    fn status_class_thresholds() {
        assert_eq!(status_class(Some(5.0)), "critical");
        assert_eq!(status_class(Some(10.0)), "critical");
        assert_eq!(status_class(Some(20.0)), "warning");
        assert_eq!(status_class(Some(80.0)), "ok");
        assert_eq!(status_class(None), "ok");
    }

    fn window(kind: WindowKind, used_percent: f64) -> UsageWindow {
        UsageWindow {
            kind,
            label: String::new(),
            used_percent,
            window_duration: None,
            resets_at: None,
        }
    }

    fn ok_entry(kind: ProviderKind, windows: Vec<UsageWindow>) -> ProviderEntry {
        ProviderEntry {
            kind,
            result: Ok(ProviderUsage {
                plan: None,
                account: None,
                windows,
                credits: None,
            }),
        }
    }

    fn snapshot(providers: Vec<ProviderEntry>) -> UsageSnapshot {
        UsageSnapshot {
            updated_at: Utc::now(),
            providers,
        }
    }

    fn update_fields(cmd: ModelUsageCmd) -> (String, Vec<BarButtonSegment>, Option<&'static str>) {
        let ModelUsageCmd::Update {
            label,
            segments,
            class,
        } = cmd;
        (label, segments, class)
    }

    #[test]
    fn segments_empty_when_provider_icons_off() {
        let snap = snapshot(vec![ok_entry(
            ProviderKind::Kimi,
            vec![window(WindowKind::Session, 20.0)],
        )]);
        let (label, segments, _) =
            update_fields(summarize(&snap, &ModelUsageStatus::Loaded, false));
        assert!(segments.is_empty());
        assert_eq!(label, "Kimi 80%");
    }

    #[test]
    fn segments_carry_icon_class_and_percent() {
        let snap = snapshot(vec![
            ok_entry(ProviderKind::Claude, vec![window(WindowKind::Weekly, 18.0)]),
            ok_entry(ProviderKind::Codex, vec![window(WindowKind::Session, 61.0)]),
            ok_entry(ProviderKind::Kimi, vec![window(WindowKind::Session, 4.0)]),
        ]);
        let (_, segments, _) = update_fields(summarize(&snap, &ModelUsageStatus::Loaded, true));

        assert_eq!(segments.len(), 3);
        assert_eq!(segments[0].icon_name, "si-claude-symbolic");
        assert_eq!(segments[0].css_class, "claude");
        assert_eq!(segments[0].text, "82%");
        assert_eq!(segments[1].icon_name, "tb-brand-openai-symbolic");
        assert_eq!(segments[1].css_class, "codex");
        assert_eq!(segments[1].text, "39%");
        assert_eq!(segments[2].icon_name, "si-kimi-symbolic");
        assert_eq!(segments[2].css_class, "kimi");
        assert_eq!(segments[2].text, "96%");
    }

    #[test]
    fn failed_providers_get_no_segment() {
        let snap = snapshot(vec![
            ProviderEntry {
                kind: ProviderKind::Claude,
                result: Err(ModelUsageErrorKind::Network),
            },
            ok_entry(ProviderKind::Kimi, vec![window(WindowKind::Weekly, 50.0)]),
        ]);
        let (label, segments, _) = update_fields(summarize(&snap, &ModelUsageStatus::Loaded, true));
        assert_eq!(segments.len(), 1);
        assert_eq!(segments[0].css_class, "kimi");
        assert_eq!(label, "Kimi 50%");
    }
}
