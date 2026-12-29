// SPDX-License-Identifier: AGPL-3.0-or-later
//! The clauses of a policy or a contract with their numbers typed: 2.1 under
//! heading 2, and (a) and (i) under that (issue #547). Real ones are items of
//! a list that counts under its heading, so they stay right when one goes.

use super::{ByHand, Line, Meant, Typed, number_before};
use crate::{BlockKind, Counting, Document, EditError, Patch};

/// How deep they go: 2.1, (a) and (i).
const DEEPEST: usize = 3;

/// One of them.
#[derive(Debug, Clone)]
struct Clause {
    block: usize,
    /// How far in, from nought.
    depth: usize,
    /// Which it is of those beside it.
    count: usize,
    /// How many letters its number is, with the space after it.
    long: usize,
    /// Its whole number as people say it, such as `2.1(a)`.
    number: String,
}

/// Those with nothing between them.
pub(super) struct Run(Vec<Clause>);

impl Run {
    fn blocks(&self) -> std::ops::Range<usize> {
        let at = |c: Option<&Clause>| c.map_or(0, |c| c.block);
        at(self.0.first())..at(self.0.last()) + 1
    }

    pub(super) fn numbers(&self) -> impl Iterator<Item = String> {
        self.0.iter().map(|c| c.number.clone())
    }

    /// Itself, as something to make real.
    pub(super) fn by_hand(&self) -> ByHand {
        ByHand {
            what: Meant::Clauses,
            blocks: self.blocks(),
            words: String::new(),
            count: self.0.len(),
        }
    }
}

impl Document {
    /// The clauses under the headings at `heads`, or none where one of them
    /// does not count on from the one before, or a list counts otherwise.
    fn runs_of_clauses(&self, heads: &[usize], lines: &[Option<Line>]) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        // The heading's number, and how many there are so far at each depth.
        let mut over: Option<String> = None;
        let mut now = [0_usize; DEEPEST];
        let mut open = false;
        // Those that the one at each depth is under.
        let mut around: [String; DEEPEST] = Default::default();
        for (n, line) in lines.iter().enumerate() {
            let typed = line.as_ref().and_then(|l| number_before(&l.text));
            if heads.contains(&n) {
                over = typed.map(|t| t.number.to_owned());
                now = [0; DEEPEST];
                open = false;
                continue;
            }
            let (Some(line), Some(typed), Some(over)) = (line, typed, &over) else {
                open = false;
                continue;
            };
            let under = typed.number.strip_prefix(over.as_str());
            let under = under.and_then(|u| u.strip_prefix('.'));
            let depth = match under {
                Some(count) if count == (now[0] + 1).to_string() => 0,
                _ => match inner(&typed, &now) {
                    Some(depth) if open => depth,
                    // One that is none of ours says that all are not.
                    _ if typed.number.contains('.') || typed.before == "(" => return Vec::new(),
                    _ => {
                        open = false;
                        continue;
                    }
                },
            };
            if line.look.centred
                || line.boxed
                || self.after_letters(&line.range, typed.long).is_none()
            {
                return Vec::new();
            }
            now[depth] += 1;
            now[depth + 1..].fill(0);
            let own = match depth {
                0 => typed.number.to_owned(),
                _ => format!("{}({})", around[depth - 1], typed.number),
            };
            around[depth].clone_from(&own);
            let clause = Clause {
                block: line.block,
                depth,
                count: now[depth],
                long: typed.long,
                number: own,
            };
            match runs.last_mut().filter(|_| open) {
                Some(run) => run.0.push(clause),
                None => runs.push(Run(vec![clause])),
            }
            open = true;
        }
        runs
    }

    /// Finds them where the headings have typed numbers for Quoin to keep.
    pub(super) fn clauses_by_hand(
        &self,
        solid: &[usize],
        lines: &[Option<Line>],
        found: &mut Vec<ByHand>,
    ) {
        if !found.iter().any(|f| f.what == Meant::HeadingNumbers) {
            return;
        }
        let runs = self.clause_runs(solid, lines, found);
        let all: usize = runs.iter().map(|r| r.0.len()).sum();
        let (Some(first), Some(last)) = (runs.first(), runs.last()) else {
            return;
        };
        let whole = first.blocks().start..last.blocks().end;
        let within = |f: &ByHand| {
            let mine = |r: &Run| {
                let blocks = r.blocks();
                blocks.start <= f.blocks.start && f.blocks.end <= blocks.end
            };
            f.what == Meant::Numbers && runs.iter().any(mine)
        };
        // Every numbered list after a clause would count as one.
        let other = |f: &ByHand| f.what == Meant::Numbers && !within(f);
        let real = |b: &crate::Block| b.kind == BlockKind::EnumItem;
        if all < 2 || found.iter().any(other) || self.blocks().iter().any(real) {
            return;
        }
        found.retain(|f| !within(f));
        let line = lines.iter().flatten().find(|l| l.block == whole.start);
        let words = line.map_or_else(String::new, |l| l.text.clone());
        found.push(ByHand {
            what: Meant::Clauses,
            blocks: whole,
            words: words.chars().skip(first.0[0].long).collect(),
            count: all,
        });
        self.mentions_by_hand(&runs, found);
    }

    fn clause_runs(&self, solid: &[usize], lines: &[Option<Line>], found: &[ByHand]) -> Vec<Run> {
        let is_head = |n: &usize| {
            let block = solid[*n];
            let head = |f: &&ByHand| matches!(f.what, Meant::Heading(_)) && f.blocks.start == block;
            found.iter().any(|f| head(&f))
        };
        let heads: Vec<usize> = (0..lines.len()).filter(is_head).collect();
        self.runs_of_clauses(&heads, lines)
    }

    /// The runs of what is `found`, for each to be made on its own.
    pub(super) fn all_clauses(&self, found: &[ByHand]) -> Vec<Run> {
        let solid = self.solid_blocks();
        let lines: Vec<Option<Line>> = solid.iter().map(|i| self.line(*i)).collect();
        self.clause_runs(&solid, &lines, found)
    }

    /// Has the paragraphs of `run` be items of a list.
    pub(super) fn make_clauses(&mut self, run: &Run) -> Result<(), EditError> {
        let mut text = String::new();
        for (n, clause) in run.0.iter().enumerate().rev() {
            self.unhang(clause.block)?;
            self.cut_letters(clause.block, clause.long)?;
            let inside = "  ".repeat(clause.depth);
            let sign = match n == 0 && clause.count > 1 {
                true => format!("{}.", clause.count),
                false => "+".into(),
            };
            let words = self.source()[self.own_words(clause.block)].to_owned();
            let words = words.replace('\n', &format!("\n{inside}  "));
            text.insert_str(0, &format!("{inside}{sign} {words}\n"));
        }
        let blocks = run.blocks();
        let range = self.blocks()[blocks.start].range.start..self.own_words(blocks.end - 1).end;
        let text = text.trim_end().to_owned();
        self.apply_locked(&Patch { range, text })?;
        Ok(())
    }

    /// Has the first numbered list, and all after it, count under the number
    /// of its heading.
    pub(super) fn count_clauses(&mut self) -> Result<(), EditError> {
        let item = |b: &crate::Block| b.kind == BlockKind::EnumItem;
        let Some(first) = self.blocks().iter().position(item) else {
            return Ok(());
        };
        if self.counting_at(first) != Counting::Clauses {
            let (patch, _) = self.set_clauses(first)?;
            self.apply_locked(&patch)?;
        }
        Ok(())
    }
}

/// How deep the letter or numeral `typed` in brackets is, by what comes next.
fn inner(typed: &Typed, now: &[usize; DEEPEST]) -> Option<usize> {
    if typed.after != ")" {
        return None;
    }
    let next = |sign, depth: usize| super::counted(sign, now[depth] + 1) == typed.number;
    if now[1] > 0 && now[2] > 0 && next('i', 2) {
        return Some(2);
    }
    match () {
        () if now[0] > 0 && next('a', 1) => Some(1),
        () if now[1] > 0 && next('i', 2) => Some(2),
        () => None,
    }
}
