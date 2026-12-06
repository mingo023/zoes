//! Capture steps for the bots.v2 screens, run against `.ui-review/fixture/fixture.ts` with `FIXTURE_BOTS_V2`
//! (`botlist*` names in capture.sh). Each slice of the generic bots work appends its own steps here.

use super::Step;

pub(super) const STEPS: &[(&str, Step)] = &[("botlist", |d, window, cx| d.open_bots(window, cx))];
