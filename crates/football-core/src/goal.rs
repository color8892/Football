use super::*;

pub(super) const FRAME: u128 = 1;

pub(super) fn add_goal(world: &mut PhysicsWorld) {
    add_at(world, GOAL_Z, -1.);
}

pub(super) fn add_at(world: &mut PhysicsWorld, line: f32, outward: f32) {
    let mut panel = |x, y, z, hx, hy, hz, net| {
        let shape = ColliderBuilder::cuboid(hx, hy, hz);
        let material = if net {
            shape
                .restitution(0.05)
                .restitution_combine_rule(CoefficientCombineRule::Min)
        } else {
            shape.restitution(0.6).user_data(FRAME)
        };
        world.insert(
            RigidBodyBuilder::fixed().translation(Vector::new(x, y, z)),
            material,
        );
    };
    for side in [-1., 1.] {
        panel(side * 3.71, 1.22, line, 0.05, 1.22, 0.05, false);
        panel(
            side * 3.71,
            1.22,
            line + outward * 0.78,
            0.025,
            1.22,
            0.73,
            true,
        );
    }
    panel(0., 2.49, line, 3.76, 0.05, 0.05, false);
    panel(0., 2.49, line + outward * 0.78, 3.71, 0.025, 0.73, true);
    panel(0., 1.22, line + outward * 1.525, 3.71, 1.22, 0.025, true);
}

pub(super) fn inside(center: Vector) -> bool {
    center.x.abs() + R <= 3.66 && center.y + R <= 2.44 && center.y >= 0.
}
