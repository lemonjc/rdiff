//! Session statistics for the stats dialog (text and binary sessions).

use crate::session::{InputSlot, Session};
use crate::view_model::InputModel;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputStats {
    pub lines: usize,
    pub bytes: usize,
    pub encoding: String,
    pub line_ending: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionStats {
    pub inputs: Vec<InputStats>,
    pub binary: bool,
    /// For binary sessions: whether every input has identical bytes.
    pub binary_all_equal: Option<bool>,
    /// Pairwise text/byte equality: (a, b, equal).
    pub pairwise_equal: Vec<(usize, usize, bool)>,
    pub conflict_total: usize,
    pub solved: usize,
    pub unsolved: usize,
    pub whitespace_conflicts: usize,
    pub changed_rows: usize,
}

fn input_stats(slot: &InputSlot) -> InputStats {
    InputStats {
        lines: slot.source.lines.len(),
        bytes: slot.source.raw.len(),
        encoding: slot.source.encoding.label().to_owned(),
        line_ending: slot.source.line_ending.label().to_owned(),
    }
}

/// Binary equality: all inputs have identical raw bytes.
pub fn binary_inputs_equal(inputs: &[InputSlot]) -> bool {
    inputs
        .first()
        .map(|first| {
            inputs
                .iter()
                .all(|slot| slot.source.raw == first.source.raw)
        })
        .unwrap_or(true)
}

pub fn compute_stats(session: &Session, model: &InputModel) -> SessionStats {
    let inputs: Vec<InputStats> = session.inputs.iter().map(input_stats).collect();
    let binary = session.is_binary;
    let binary_all_equal = binary.then(|| binary_inputs_equal(&session.inputs));
    let mut pairwise_equal = Vec::new();
    for a in 0..session.inputs.len() {
        for b in (a + 1)..session.inputs.len() {
            let equal = if binary {
                session.inputs[a].source.raw == session.inputs[b].source.raw
            } else {
                session.inputs[a].source.lines == session.inputs[b].source.lines
            };
            pairwise_equal.push((a, b, equal));
        }
    }
    let conflict_total = session
        .doc
        .as_ref()
        .map(|doc| {
            doc.groups
                .iter()
                .filter(|group| group.kind == rdiff_core::GroupKind::Conflict)
                .count()
        })
        .unwrap_or(0);
    let solved = session
        .doc
        .as_ref()
        .map(|doc| doc.solved_conflicts())
        .unwrap_or(0);
    let unsolved = session
        .doc
        .as_ref()
        .map(|doc| doc.unsolved_conflicts())
        .unwrap_or(0);
    let whitespace_conflicts = session
        .doc
        .as_ref()
        .map(|doc| doc.whitespace_conflicts())
        .unwrap_or(0);
    SessionStats {
        inputs,
        binary,
        binary_all_equal,
        pairwise_equal,
        conflict_total,
        solved,
        unsolved,
        whitespace_conflicts,
        changed_rows: model.changed.iter().filter(|changed| **changed).count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::InputOrigin;
    use rdiff_core::SourceText;

    fn slot(text: &str) -> InputSlot {
        InputSlot {
            source: SourceText::from_text(text),
            origin: InputOrigin::Memory {
                name: "m".to_owned(),
            },
            encoding_manual: false,
        }
    }

    #[test]
    fn text_stats_report_inputs_pairwise_and_conflicts() {
        let mut session = Session {
            inputs: vec![slot("a\nkeep\n"), slot("b\nkeep\n"), slot("c\nkeep\n")],
            merge: true,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let model = InputModel::build(
            &session.rows,
            session.three_way(),
            session.merge_active(),
            session.doc.as_ref(),
        );
        let stats = compute_stats(&session, &model);
        assert_eq!(stats.inputs.len(), 3);
        assert_eq!(stats.inputs[0].lines, 2);
        assert_eq!(stats.inputs[0].encoding, "UTF-8");
        assert_eq!(stats.inputs[0].line_ending, "LF");
        assert!(!stats.binary);
        assert_eq!(stats.binary_all_equal, None);
        assert_eq!(
            stats.pairwise_equal,
            vec![(0, 1, false), (0, 2, false), (1, 2, false)]
        );
        assert_eq!(stats.conflict_total, 1);
        assert_eq!(stats.solved, 0);
        assert_eq!(stats.unsolved, 1);
        assert_eq!(stats.changed_rows, 1);

        session.doc.as_mut().unwrap().choose(0, rdiff_core::Side::C);
        let model = InputModel::build(
            &session.rows,
            session.three_way(),
            session.merge_active(),
            session.doc.as_ref(),
        );
        let stats = compute_stats(&session, &model);
        assert_eq!(stats.conflict_total, 1);
        assert_eq!(stats.solved, 1);
        assert_eq!(stats.unsolved, 0);

        let same = Session {
            inputs: vec![slot("x\n"), slot("x\n")],
            ..Session::empty()
        };
        let model = InputModel::build(&same.rows, false, false, None);
        let stats = compute_stats(&same, &model);
        assert_eq!(stats.pairwise_equal, vec![(0, 1, true)]);
        assert_eq!(stats.conflict_total, 0);
    }

    #[test]
    fn binary_stats_report_byte_sizes_and_equality() {
        let a = SourceText::from_bytes(None, b"abc\0def".to_vec());
        let b = SourceText::from_bytes(None, b"abc\0def".to_vec());
        let mut session = Session {
            inputs: vec![
                InputSlot {
                    source: a,
                    origin: InputOrigin::Memory {
                        name: "a".to_owned(),
                    },
                    encoding_manual: false,
                },
                InputSlot {
                    source: b,
                    origin: InputOrigin::Memory {
                        name: "b".to_owned(),
                    },
                    encoding_manual: false,
                },
            ],
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        let model = InputModel::build(&session.rows, false, false, None);
        let stats = compute_stats(&session, &model);
        assert!(stats.binary);
        assert_eq!(stats.binary_all_equal, Some(true));
        assert_eq!(stats.inputs[0].bytes, 7);
        assert_eq!(stats.pairwise_equal, vec![(0, 1, true)]);
    }
}
