//! Worked-out solutions that hints are read from, for puzzles where a hint has to come
//! from a whole solution rather than from a look at the next move alone.

/// A solution worked out ahead: each position on the way, with the move made from it.
///
/// A plan stays useful while the player follows it, and after undoing back along it;
/// once they leave it, [`Plan::next_move`] says so and a new plan is needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan<S, M> {
    steps: Vec<(S, M)>,
}

impl<S, M: Copy> Plan<S, M> {
    /// A plan of `steps`: each position, in order, with the move made from it.
    #[must_use]
    pub fn new(steps: Vec<(S, M)>) -> Self {
        Self { steps }
    }

    /// Number of moves in the plan.
    #[must_use]
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    /// Whether the plan has no moves (the puzzle was already solved).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The move the plan makes from `position`, or `None` once the player has left it.
    ///
    /// A plan can pass the same position twice; the move after its last visit is the
    /// one given, which skips the detour and always moves the plan on.
    ///
    /// `Q: ?Sized` lets a plan of `Vec<u8>` positions be asked about a borrowed `[u8]`.
    #[must_use]
    pub fn next_move<Q: ?Sized>(&self, position: &Q) -> Option<M>
    where
        S: PartialEq<Q>,
    {
        self.steps
            .iter()
            .rev()
            .find(|(step, _)| step == position)
            .map(|&(_, mv)| mv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_move_follows_the_last_visit_and_ends_off_the_plan() {
        // Positions 1 -> 2 -> 1 -> 3: the detour through 2 is skipped from 1.
        let plan = Plan::new(vec![(1, 'a'), (2, 'b'), (1, 'c')]);

        assert_eq!(plan.next_move(&1), Some('c'));
        assert_eq!(plan.next_move(&2), Some('b'));
        assert_eq!(plan.next_move(&9), None);
        assert_eq!(plan.len(), 3);
    }
}
