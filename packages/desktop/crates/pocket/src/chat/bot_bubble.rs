use super::user_bubble::Tint;
use chat::{Block, Row, Transcript};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use theme::*;

const RADIUS: f32 = 22.;
/// The corner where a bubble meets the next one of a run.
const JOINED: f32 = 6.;
/// A bubble's widest, of the reading width.
const WIDTH: f32 = 0.7;
const PAD_X: f32 = 12.;
const PAD_Y: f32 = 8.;
/// What parts of one message are apart, as the list sets them; inside a bubble it's padding.
pub(super) const INSIDE_GAP: f32 = 10.;
/// The gap between two bubbles of a run.
pub(super) const RUN_GAP: f32 = 2.;

pub(super) const TEXT_SIZE: f32 = 15.;
pub(super) const LINE_HEIGHT: f32 = 22.;

const LIGHT_INK: u32 = ui::FACE_EYES;
const DARK_INK: u32 = 0x171717;

/// What lies against one side of a bubble row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Join {
    /// Nothing of a bubble.
    Apart,
    /// Another row of the same message: one bubble runs on through it.
    Same,
    /// The next message's bubble.
    Next,
}

/// Whether `row` is part of a bot's reply, drawn in its bubble: its answer's text, not what it said between steps or a plan.
pub(super) fn bubbled(t: &Transcript, row: &Row) -> bool {
    match row {
        Row::Text { turn, block, .. } => {
            t.turns.get(*turn).is_some_and(|turn_| matches!(turn_.blocks.get(*block), Some(Block::Text(_))) && !chat::narrates(turn_, *block))
        }
        _ => false,
    }
}

fn join(t: &Transcript, row: &Row, other: Option<&Row>) -> Join {
    match other {
        Some(other) if bubbled(t, other) && same_message(row, other) => Join::Same,
        Some(other) if bubbled(t, other) => Join::Next,
        _ => Join::Apart,
    }
}

fn same_message(a: &Row, b: &Row) -> bool {
    matches!((a, b), (Row::Text { turn: x, block: i, .. }, Row::Text { turn: y, block: j, .. }) if (x, i) == (y, j))
}

/// What lies above and below the bubble row `ix`. `revealed` is how much of its message has streamed in, if it is still
/// streaming: a row past it isn't drawn yet, so the bubble ends where the last drawn row does.
pub(super) fn neighbours(t: &Transcript, rows: &[Row], ix: usize, revealed: Option<usize>) -> (Join, Join) {
    let row = &rows[ix];
    let above = join(t, row, ix.checked_sub(1).and_then(|i| rows.get(i)));
    let below = rows.get(ix + 1).filter(|next| match (next, revealed) {
        (Row::Text { range, .. }, Some(cut)) if same_message(row, next) => range.start < cut,
        _ => true,
    });
    (above, join(t, row, below))
}

/// A bubble row's corners and padding by what lies against it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Shape {
    top_left: f32,
    top_right: f32,
    bottom_left: f32,
    bottom_right: f32,
    pub(super) above: Join,
    pub(super) below: Join,
}

impl Shape {
    pub(super) fn of(above: Join, below: Join) -> Self {
        let (top_left, top_right) = match above {
            Join::Apart => (RADIUS, RADIUS),
            Join::Same => (0., 0.),
            Join::Next => (JOINED, RADIUS),
        };
        let (bottom_left, bottom_right) = match below {
            Join::Apart => (RADIUS, RADIUS),
            Join::Same => (0., 0.),
            Join::Next => (JOINED, RADIUS),
        };
        Self { top_left, top_right, bottom_left, bottom_right, above, below }
    }

    /// The gap the list leaves above the row: a message's later rows sit inside its bubble, and a run's bubbles are close.
    pub(super) fn gap(self, listed: f32) -> f32 {
        match self.above {
            Join::Same => 0.,
            Join::Next => RUN_GAP,
            Join::Apart => listed,
        }
    }

    fn spans(self) -> bool {
        self.above == Join::Same || self.below == Join::Same
    }
}

/// `body` in a bubble to the left of a `width` wide column. Rows of one message take the same width, so their parts line up
/// as one bubble.
pub(super) fn bubble(body: impl IntoElement, shape: Shape, width: f32) -> Div {
    let widest = px(width * WIDTH);
    let inner = div()
        .min_w_0()
        .max_w(widest)
        .when(shape.spans(), |d| d.w(widest))
        .bg(BUBBLE)
        .rounded_tl(px(shape.top_left))
        .rounded_tr(px(shape.top_right))
        .rounded_bl(px(shape.bottom_left))
        .rounded_br(px(shape.bottom_right))
        .px(px(PAD_X))
        .pt(px(if shape.above == Join::Same { INSIDE_GAP } else { PAD_Y }))
        .pb(px(if shape.below == Join::Same { 0. } else { PAD_Y }))
        .child(body);
    div().w_full().flex().flex_col().items_start().child(inner)
}

fn contrast(a: u32, b: u32) -> f32 {
    theme::contrast::ratio(a << 8 | 0xff, b << 8 | 0xff)
}

/// The ink that reads best on `fill`.
fn ink_on(fill: u32) -> u32 {
    if contrast(fill, LIGHT_INK) >= contrast(fill, DARK_INK) { LIGHT_INK } else { DARK_INK }
}

/// A bot's prompts in its tone, with the ink that reads on it. The tones are the same in light and dark mode.
pub(super) fn tint(face: ui::Face) -> Tint {
    let fill = face.tone.hex();
    Tint { fill: rgb(fill).into(), ink: rgb(ink_on(fill)).into() }
}

#[cfg(test)]
mod tests {
    use super::{Join, Shape, bubbled, contrast, ink_on, neighbours};
    use chat::{Block, Message, Row, ToolCall, ToolKind, ToolStatus, Transcript, Turn};

    fn text(id: &str) -> Block {
        Block::Text(Message { id: id.into(), at: 1, text: "x".into() })
    }

    fn shell() -> Block {
        Block::Tool(ToolCall {
            id: "t".into(),
            name: "x".into(),
            kind: ToolKind::Shell { command: "ls".into(), description: String::new() },
            status: ToolStatus::Ok,
            output: None,
            duration_ms: None,
            at: 1,
        })
    }

    fn transcript(blocks: Vec<Block>) -> Transcript {
        Transcript { turns: vec![Turn { id: "a".into(), prompt: None, blocks, end: None }] }
    }

    fn part(block: usize, range: std::ops::Range<usize>) -> Row {
        Row::Text { turn: 0, block, range }
    }

    #[test]
    fn a_reply_split_over_rows_is_one_bubble_with_top_middle_and_bottom_parts() {
        let t = transcript(vec![text("a")]);
        let rows = [Row::Prompt { turn: 0 }, part(0, 0..4), part(0, 5..9), part(0, 10..14), Row::End { turn: 0 }];
        let shapes: Vec<_> = (1..4).map(|ix| neighbours(&t, &rows, ix, None)).collect();
        assert_eq!(shapes, [(Join::Apart, Join::Same), (Join::Same, Join::Same), (Join::Same, Join::Apart)]);
        let (top, middle, bottom) = (Shape::of(Join::Apart, Join::Same), Shape::of(Join::Same, Join::Same), Shape::of(Join::Same, Join::Apart));
        assert_eq!([top.top_left, top.top_right, top.bottom_left, top.bottom_right], [22., 22., 0., 0.]);
        assert_eq!([middle.top_left, middle.top_right, middle.bottom_left, middle.bottom_right], [0.; 4]);
        assert_eq!([bottom.top_left, bottom.top_right, bottom.bottom_left, bottom.bottom_right], [0., 0., 22., 22.]);
    }

    #[test]
    fn a_reply_in_one_row_has_all_its_corners_round() {
        let t = transcript(vec![text("a")]);
        let rows = [Row::Prompt { turn: 0 }, part(0, 0..4)];
        assert_eq!(neighbours(&t, &rows, 1, None), (Join::Apart, Join::Apart));
        assert_eq!(Shape::of(Join::Apart, Join::Apart).top_left, 22.);
    }

    #[test]
    fn a_row_the_stream_has_not_reached_leaves_the_bubble_ending_above_it() {
        let t = transcript(vec![text("a")]);
        let rows = [part(0, 0..4), part(0, 5..9)];
        assert_eq!(neighbours(&t, &rows, 0, Some(3)), (Join::Apart, Join::Apart));
        assert_eq!(neighbours(&t, &rows, 0, Some(6)), (Join::Apart, Join::Same));
    }

    #[test]
    fn two_replies_in_a_row_are_two_bubbles_whose_meeting_corners_are_small() {
        let t = transcript(vec![text("a"), text("b")]);
        let rows = [part(0, 0..4), part(1, 0..4)];
        let (above, below) = (neighbours(&t, &rows, 0, None), neighbours(&t, &rows, 1, None));
        assert_eq!((above, below), ((Join::Apart, Join::Next), (Join::Next, Join::Apart)));
        let first = Shape::of(above.0, above.1);
        assert_eq!([first.bottom_left, first.bottom_right], [6., 22.]);
        assert_eq!(Shape::of(below.0, below.1).top_left, 6.);
        assert_eq!(Shape::of(Join::Next, Join::Apart).gap(14.), 2.);
        assert_eq!(Shape::of(Join::Apart, Join::Apart).gap(14.), 14.);
        assert_eq!(Shape::of(Join::Same, Join::Apart).gap(14.), 0.);
    }

    #[test]
    fn only_the_answer_is_bubbled_not_what_was_said_between_steps() {
        let t = transcript(vec![text("narration"), shell(), text("answer")]);
        assert!(!bubbled(&t, &part(0, 0..1)));
        assert!(bubbled(&t, &part(2, 0..1)));
        assert!(!bubbled(&t, &Row::Prompt { turn: 0 }));
        assert!(!bubbled(&t, &part(5, 0..1)), "a block that isn't there");
    }

    #[test]
    fn every_tone_has_ink_that_reads_on_it() {
        for tone in ui::FaceTone::ALL {
            let fill = tone.hex();
            assert!(contrast(fill, ink_on(fill)) >= 4.5, "{}", tone.label());
        }
    }
}
