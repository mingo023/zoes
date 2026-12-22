use super::catalog::Setting;

pub(super) const ROWS: &[Setting] = &[Setting::switch("enable-bots", "Agents", "Bots", |s| s.bots.enabled, |s, on| s.bots.enabled = on)
    .hint("Chat with bots, give them tasks and review their work. Hiding Bots here doesn't stop queues or schedules. Pause a bot to stop new work.")
    .effect(|d, cx| {
        d.agents.bots_enabled = d.store.bots.enabled;
        d.automations_changed(cx);
    })];
