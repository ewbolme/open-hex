//! The English texts of a summary and their caps.

use tactical_executor::OperationalPosture;

/// Longest `national_intent` in bytes.
const MAX_INTENT_BYTES: usize = 1_024;
/// Longest `objectives_summary` in bytes.
const MAX_OBJECTIVES_BYTES: usize = 256;

/// The main effort as the intent names it.
pub(super) struct MainEffortText<'a> {
    /// Command node of the theatre.
    pub(super) theater: &'a str,
    /// Coordinate and place name of the target.
    pub(super) target: String,
}

/// What the free units of a theatre are to do.
pub(super) enum TheaterTask {
    /// Take the hexes with these labels, best first; there is at least one.
    Capture(Vec<String>),
    /// March toward the hex with this label.
    Advance(String),
    /// Stand and defend.
    Hold,
}

/// Writes whether the power is at war and where its main effort lies.
pub(super) fn national_intent(is_at_war: bool, main_effort: Option<MainEffortText<'_>>) -> String {
    let intent = match main_effort {
        Some(MainEffortText { theater, target }) => {
            format!("The power is at war. The main effort is theatre {theater} against {target}.")
        }
        None if is_at_war => {
            "The power is at war. No theatre has a capture target, so there is no main effort."
                .to_owned()
        }
        None => "The power is not at war. Every theatre holds.".to_owned(),
    };
    cut_to_bytes(&intent, MAX_INTENT_BYTES).to_owned()
}

/// Writes posture, task and garrisons of a theatre.
pub(super) fn objectives_summary(
    posture: OperationalPosture,
    task: &TheaterTask,
    garrison_count: usize,
) -> String {
    let posture_name = posture_name(posture);
    let garrisons = garrison_sentence(garrison_count);
    let text = match task {
        TheaterTask::Capture(targets) => capture_text(posture_name, targets, &garrisons),
        TheaterTask::Advance(target) => {
            format!("{posture_name}. Advance toward {target}.{garrisons}")
        }
        TheaterTask::Hold if posture == OperationalPosture::Defensive => {
            format!("{posture_name}. Hold the own hexes nearest the enemy.{garrisons}")
        }
        TheaterTask::Hold => {
            format!("{posture_name}. Every free unit holds where it stands.{garrisons}")
        }
    };
    cut_to_bytes(&text, MAX_OBJECTIVES_BYTES).to_owned()
}

/// English name of a posture at the start of a sentence.
fn posture_name(posture: OperationalPosture) -> &'static str {
    match posture {
        OperationalPosture::Offensive => "Offensive",
        OperationalPosture::Balanced => "Balanced",
        OperationalPosture::Defensive => "Defensive",
        OperationalPosture::Hold => "Hold",
    }
}

/// Says how many victory hexes are garrisoned, with a space before it; empty when none is.
fn garrison_sentence(garrison_count: usize) -> String {
    match garrison_count {
        0 => String::new(),
        1 => " Hold 1 victory hex.".to_owned(),
        count => format!(" Hold {count} victory hexes."),
    }
}

/// Names all targets when they fit. Otherwise it names as many of the best as fit and ends with the
/// count of the rest; the name of the best target is shortened when it alone is too long.
fn capture_text(posture_name: &str, targets: &[String], garrisons: &str) -> String {
    let complete_text = format!(
        "{posture_name}. Capture {}.{garrisons}",
        list_with_rest(targets, 0)
    );
    if complete_text.len() <= MAX_OBJECTIVES_BYTES {
        return complete_text;
    }
    let text_of = |named: &[String], rest: usize| {
        let list = list_with_rest(named, rest);
        format!("{posture_name}.{garrisons} Capture {list}.")
    };
    let shorter_text = (1..targets.len()).rev().find_map(|named_count| {
        let named = targets.get(..named_count)?;
        let text = text_of(named, targets.len() - named_count);
        (text.len() <= MAX_OBJECTIVES_BYTES).then_some(text)
    });
    shorter_text.unwrap_or_else(|| {
        let rest = targets.len().saturating_sub(1);
        let frame_length = text_of(&[String::new()], rest).len();
        let room = MAX_OBJECTIVES_BYTES.saturating_sub(frame_length);
        let best_target = targets.first().map_or("", String::as_str);
        text_of(&[cut_to_bytes(best_target, room).to_owned()], rest)
    })
}

/// Joins labels to an English list that ends with `rest` more, when there are any.
fn list_with_rest(labels: &[String], rest: usize) -> String {
    let mut items = labels.to_vec();
    if rest > 0 {
        items.push(format!("{rest} more"));
    }
    match items.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, others)) => format!("{} and {last}", others.join(", ")),
        None => String::new(),
    }
}

/// Cuts `text` to at most `max_bytes` bytes without splitting a character.
fn cut_to_bytes(text: &str, max_bytes: usize) -> &str {
    let length = (0..=max_bytes.min(text.len()))
        .rev()
        .find(|&length| text.is_char_boundary(length));
    length.and_then(|length| text.get(..length)).unwrap_or("")
}
