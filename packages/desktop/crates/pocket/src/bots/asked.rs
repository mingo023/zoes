//! A page of the shown bot, asked of pocketd once; pocketd then sends each change itself.

#[derive(Default)]
pub(crate) struct Asked {
    bot: Option<String>,
    request: String,
    failed: bool,
}

impl Asked {
    /// The bot shown is now `shown`: another one is asked for with `ask`, which gives the request's id.
    pub(crate) fn show(&mut self, shown: Option<String>, ask: impl FnOnce(&str) -> String) {
        if shown == self.bot {
            return;
        }
        let request = shown.as_deref().map(ask).unwrap_or_default();
        *self = Self { bot: shown, request, failed: false };
    }

    /// Whether pocketd's refusal of `request` is of what was last asked for.
    pub(crate) fn refused(&mut self, request: &str) -> bool {
        let ours = !request.is_empty() && self.request == request;
        self.failed |= ours;
        ours
    }

    pub(crate) fn failed(&self) -> bool {
        self.failed
    }
}

#[cfg(test)]
mod tests {
    use super::Asked;

    #[test]
    fn a_bot_is_asked_for_once_until_another_shows() {
        let mut asked = Asked::default();
        let mut sent = Vec::new();
        for bot in ["mira", "mira", "pip"] {
            asked.show(Some(bot.into()), |b| {
                sent.push(b.to_string());
                format!("req-{b}")
            });
        }
        assert_eq!(sent, ["mira", "pip"]);
    }

    #[test]
    fn only_the_last_ask_can_fail_and_asking_anew_clears_it() {
        let mut asked = Asked::default();
        assert!(!asked.refused(""));
        asked.show(Some("mira".into()), |_| "r1".into());
        asked.show(Some("pip".into()), |_| "r2".into());
        assert!(!asked.refused("r1") && !asked.failed());
        assert!(asked.refused("r2") && asked.failed());
        asked.show(Some("mira".into()), |_| "r3".into());
        assert!(!asked.failed());
    }
}
