//! The stick still points where the passer wanted the ball when control goes
//! to the receiver. That says nothing about the receiver: he comes to the
//! ball on his own until the player gives a new direction.
use super::*;

#[derive(Default)]
pub(super) struct Handover {
    /// The stick at the last command to the player on the ball.
    left: V,
}

/// Another direction than before. Letting one of two keys go is none.
fn turned(now: V, before: V) -> bool {
    let axis = |a: f32, b: f32| {
        (a.abs() > 0.45 && a * b <= 0.) || (a * b > 0. && a.abs() > b.abs() + 0.35)
    };
    axis(now.x, before.x) || axis(now.z, before.z)
}

impl Handover {
    /// Whether the stick moves the selected player.
    pub(super) fn steers(&mut self, m: &Match, i: usize, input: Input) -> bool {
        let stick = orders::stick(input.x, input.z);
        if m.owner == Some(i) {
            self.left = stick;
            return true;
        }
        if m.owner.is_none() && m.last == i {
            // Just kicked, and nobody else selected yet.
            return true;
        }
        let coming = m.owner.is_none() && m.last < m.field.n;
        if coming && !input.switch && stick != V::ZERO && !turned(stick, self.left) {
            return false;
        }
        // From here on the same direction counts as new.
        self.left = V::ZERO;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Player 1 has passed to 2, who waits beside the way of the ball.
    fn passed(left: V) -> (Match, Handover) {
        let mut m = Match::new(Options {
            size: 11,
            realistic_physics: true,
            ..Default::default()
        });
        m.tick = 100;
        m.owner = Some(1);
        m.last = 1;
        let mut h = Handover::default();
        assert!(h.steers(&m, 1, input(left)));
        m.owner = None;
        (m, h)
    }

    fn input(v: V) -> Input {
        Input {
            x: v.x,
            z: v.z,
            ..Default::default()
        }
    }

    #[test]
    fn a_direction_kept_from_the_pass_leaves_the_receiver_alone() {
        let (m, mut h) = passed(V::X);
        // The passer still belongs to the player until the change.
        assert!(h.steers(&m, 1, input(V::X)));
        for _ in 0..60 {
            assert!(!h.steers(&m, 2, input(V::X)));
        }
        assert!(h.steers(&m, 2, input(V::Z)));
        // Once taken over he stays with the player.
        assert!(h.steers(&m, 2, input(V::X)));
    }

    #[test]
    fn a_new_press_of_the_same_key_takes_over() {
        let (m, mut h) = passed(V::X);
        assert!(!h.steers(&m, 2, input(V::X)));
        assert!(h.steers(&m, 2, input(V::ZERO)));
        assert!(h.steers(&m, 2, input(V::X)));
    }

    #[test]
    fn letting_go_of_one_key_is_no_new_direction_but_another_key_is() {
        let both = (V::X + V::Z).normalize();
        let (m, mut h) = passed(both);
        assert!(!h.steers(&m, 2, input(V::X)));
        let (m, mut h) = passed(V::X);
        assert!(h.steers(&m, 2, input(both)));
    }

    #[test]
    fn a_ball_from_the_opponents_or_a_switch_changes_nothing() {
        let (mut m, mut h) = passed(V::X);
        m.last = 15;
        assert!(h.steers(&m, 2, input(V::X)));
        let (m, mut h) = passed(V::X);
        let switch = Input {
            switch: true,
            ..input(V::X)
        };
        assert!(h.steers(&m, 2, switch));
        assert!(h.steers(&m, 2, input(V::X)));
    }
}
