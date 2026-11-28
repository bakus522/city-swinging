use bevy::{
    input::mouse::MouseMotion,
    pbr::{CascadeShadowConfigBuilder, NotShadowCaster},
    prelude::*,
    window::{CursorGrabMode, PrimaryWindow},
};
use rand::Rng;

const DAY_DURATION: f32 = 600.0; // 10-minute full day-night cycle

fn main() {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "City-Swinging (Bevy 0.15)".into(),
                ..default()
            }),
            ..default()
        }))
        .init_resource::<CityBuildings>()
        .init_resource::<InputBindings>()
        .insert_resource(DayNightCycle {
            time_of_day: 0.28, // Start in bright morning/midday
        })
        .insert_resource(ClearColor(Color::srgb(0.45, 0.72, 0.95)))
        .insert_resource(AmbientLight {
            color: Color::WHITE,
            brightness: 350.0,
        })
        .add_systems(Startup, (setup_city, setup_clouds, setup_player, setup_ui, grab_cursor))
        .add_systems(
            Update,
            (
                handle_cursor_toggle,
                camera_look,
                update_day_night_cycle,
                update_clouds,
                player_movement,
                animate_humanoid,
                update_camera,
                draw_web_gizmo,
                update_hud,
            )
                .chain(),
        )
        .run();
}

#[derive(Clone, Copy)]
struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    fn ray_intersect(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<(f32, Vec3)> {
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-6 { 1.0 / dir.x } else { 1e9 },
            if dir.y.abs() > 1e-6 { 1.0 / dir.y } else { 1e9 },
            if dir.z.abs() > 1e-6 { 1.0 / dir.z } else { 1e9 },
        );

        let t1 = (self.min - origin) * inv_dir;
        let t2 = (self.max - origin) * inv_dir;

        let t_min = t1.min(t2);
        let t_max = t1.max(t2);

        let t_enter = t_min.x.max(t_min.y).max(t_min.z);
        let t_exit = t_max.x.min(t_max.y).min(t_max.z);

        if t_enter <= t_exit && t_exit >= 0.0 && t_enter <= max_dist {
            let t = if t_enter >= 0.0 { t_enter } else { t_exit };
            let hit_point = origin + dir * t;
            let normal = self.surface_normal(hit_point);
            Some((t, normal))
        } else {
            None
        }
    }

    fn surface_normal(&self, p: Vec3) -> Vec3 {
        let eps = 0.05;
        if (p.x - self.min.x).abs() < eps {
            Vec3::NEG_X
        } else if (p.x - self.max.x).abs() < eps {
            Vec3::X
        } else if (p.z - self.min.z).abs() < eps {
            Vec3::NEG_Z
        } else if (p.z - self.max.z).abs() < eps {
            Vec3::Z
        } else if (p.y - self.max.y).abs() < eps {
            Vec3::Y
        } else {
            Vec3::NEG_Y
        }
    }

    fn resolve_sphere(&self, center: &mut Vec3, radius: f32) -> Option<Vec3> {
        let closest = center.clamp(self.min, self.max);
        let diff = *center - closest;
        let dist_sq = diff.length_squared();

        if dist_sq < 1e-8 {
            // Center is strictly inside the AABB: push out through the nearest face
            let dx_min = (center.x - self.min.x).abs();
            let dx_max = (self.max.x - center.x).abs();
            let dy_min = (center.y - self.min.y).abs();
            let dy_max = (self.max.y - center.y).abs();
            let dz_min = (center.z - self.min.z).abs();
            let dz_max = (self.max.z - center.z).abs();

            let mut min_pen = dx_min;
            let mut normal = Vec3::NEG_X;
            let mut push_pos = Vec3::new(self.min.x - radius, center.y, center.z);

            if dx_max < min_pen {
                min_pen = dx_max;
                normal = Vec3::X;
                push_pos = Vec3::new(self.max.x + radius, center.y, center.z);
            }
            if dy_min < min_pen {
                min_pen = dy_min;
                normal = Vec3::NEG_Y;
                push_pos = Vec3::new(center.x, self.min.y - radius, center.z);
            }
            if dy_max < min_pen {
                min_pen = dy_max;
                normal = Vec3::Y;
                push_pos = Vec3::new(center.x, self.max.y + radius, center.z);
            }
            if dz_min < min_pen {
                min_pen = dz_min;
                normal = Vec3::NEG_Z;
                push_pos = Vec3::new(center.x, center.y, self.min.z - radius);
            }
            if dz_max < min_pen {
                normal = Vec3::Z;
                push_pos = Vec3::new(center.x, center.y, self.max.z + radius);
            }

            *center = push_pos;
            Some(normal)
        } else if dist_sq < radius * radius {
            let dist = dist_sq.sqrt();
            let normal = diff / dist;
            *center = closest + normal * radius;
            Some(normal)
        } else {
            None
        }
    }

    /// Returns the 12 edges of the AABB as (start, end, outward_normal).
    fn edges(&self) -> [(Vec3, Vec3, Vec3); 12] {
        let min = self.min;
        let max = self.max;
        let diag_xz = Vec3::new(1.0, 0.0, 1.0).normalize();
        let diag_xy = Vec3::new(1.0, 1.0, 0.0).normalize();
        let diag_yz = Vec3::new(0.0, 1.0, 1.0).normalize();

        [
            // 4 vertical edges
            (Vec3::new(min.x, min.y, min.z), Vec3::new(min.x, max.y, min.z), Vec3::new(-diag_xz.x, 0.0, -diag_xz.z)),
            (Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(diag_xz.x, 0.0, -diag_xz.z)),
            (Vec3::new(min.x, min.y, max.z), Vec3::new(min.x, max.y, max.z), Vec3::new(-diag_xz.x, 0.0, diag_xz.z)),
            (Vec3::new(max.x, min.y, max.z), Vec3::new(max.x, max.y, max.z), Vec3::new(diag_xz.x, 0.0, diag_xz.z)),
            // 4 top horizontal edges
            (Vec3::new(min.x, max.y, min.z), Vec3::new(max.x, max.y, min.z), Vec3::new(0.0, diag_yz.y, -diag_yz.z)),
            (Vec3::new(min.x, max.y, max.z), Vec3::new(max.x, max.y, max.z), Vec3::new(0.0, diag_yz.y, diag_yz.z)),
            (Vec3::new(min.x, max.y, min.z), Vec3::new(min.x, max.y, max.z), Vec3::new(-diag_xy.x, diag_xy.y, 0.0)),
            (Vec3::new(max.x, max.y, min.z), Vec3::new(max.x, max.y, max.z), Vec3::new(diag_xy.x, diag_xy.y, 0.0)),
            // 4 bottom horizontal edges
            (Vec3::new(min.x, min.y, min.z), Vec3::new(max.x, min.y, min.z), Vec3::new(0.0, -diag_yz.y, -diag_yz.z)),
            (Vec3::new(min.x, min.y, max.z), Vec3::new(max.x, min.y, max.z), Vec3::new(0.0, -diag_yz.y, diag_yz.z)),
            (Vec3::new(min.x, min.y, min.z), Vec3::new(min.x, min.y, max.z), Vec3::new(-diag_xy.x, -diag_xy.y, 0.0)),
            (Vec3::new(max.x, min.y, min.z), Vec3::new(max.x, min.y, max.z), Vec3::new(diag_xy.x, -diag_xy.y, 0.0)),
        ]
    }
}

fn closest_point_between_segments(a: Vec3, b: Vec3, c: Vec3, d: Vec3) -> (Vec3, Vec3, f32) {
    let u = b - a;
    let v = d - c;
    let w = a - c;
    let a_len = u.dot(u);
    let b_dot = u.dot(v);
    let c_len = v.dot(v);
    let d_dot = u.dot(w);
    let e_dot = v.dot(w);
    let denom = a_len * c_len - b_dot * b_dot;

    let (mut sc, mut tc) = if denom < 1e-6 {
        (0.0, if c_len > 1e-6 { (e_dot / c_len).clamp(0.0, 1.0) } else { 0.0 })
    } else {
        let s = (b_dot * e_dot - c_len * d_dot) / denom;
        let t = (a_len * e_dot - b_dot * d_dot) / denom;
        (s.clamp(0.0, 1.0), t.clamp(0.0, 1.0))
    };

    // Refine endpoints
    let p_a = a + u * sc;
    tc = if c_len > 1e-6 { ((p_a - c).dot(v) / c_len).clamp(0.0, 1.0) } else { 0.0 };
    let p_c = c + v * tc;
    sc = if a_len > 1e-6 { ((p_c - a).dot(u) / a_len).clamp(0.0, 1.0) } else { 0.0 };

    let final_a = a + u * sc;
    let final_c = c + v * tc;
    (final_a, final_c, final_a.distance(final_c))
}

#[derive(Resource, Default)]
struct CityBuildings {
    aabbs: Vec<Aabb>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    Jump,
    Swing,
    CrawlSprint,
    SprintBoost,
    DropWall,
    ToggleCursor,
}

struct ActionBinding {
    action: Action,
    keys: Vec<KeyCode>,
    mouse: Vec<MouseButton>,
    gamepad: Vec<GamepadButton>,
    hud_hint: &'static str,
}

#[derive(Resource)]
struct InputBindings {
    bindings: Vec<ActionBinding>,
}

impl Default for InputBindings {
    fn default() -> Self {
        Self {
            bindings: vec![
                ActionBinding {
                    action: Action::Jump,
                    keys: vec![KeyCode::Space],
                    mouse: vec![],
                    gamepad: vec![GamepadButton::South],
                    hud_hint: "Space/A",
                },
                ActionBinding {
                    action: Action::Swing,
                    keys: vec![KeyCode::KeyE],
                    mouse: vec![],
                    gamepad: vec![GamepadButton::RightTrigger2],
                    hud_hint: "E/RT",
                },
                ActionBinding {
                    action: Action::CrawlSprint,
                    keys: vec![KeyCode::KeyQ],
                    mouse: vec![],
                    gamepad: vec![GamepadButton::East],
                    hud_hint: "Q/B",
                },
                ActionBinding {
                    action: Action::SprintBoost,
                    keys: vec![KeyCode::ShiftLeft, KeyCode::ShiftRight],
                    mouse: vec![],
                    gamepad: vec![GamepadButton::LeftTrigger2],
                    hud_hint: "Shift/LT",
                },
                ActionBinding {
                    action: Action::DropWall,
                    keys: vec![KeyCode::KeyC],
                    mouse: vec![],
                    gamepad: vec![],
                    hud_hint: "C",
                },
                ActionBinding {
                    action: Action::ToggleCursor,
                    keys: vec![KeyCode::Escape],
                    mouse: vec![],
                    gamepad: vec![GamepadButton::Start],
                    hud_hint: "Esc",
                },
            ],
        }
    }
}

impl InputBindings {
    fn get(&self, action: Action) -> &ActionBinding {
        self.bindings
            .iter()
            .find(|b| b.action == action)
            .expect("Missing action binding")
    }

    fn pressed(
        &self,
        action: Action,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        gamepads: &Query<&Gamepad>,
    ) -> bool {
        let b = self.get(action);
        b.keys.iter().any(|k| keys.pressed(*k))
            || b.mouse.iter().any(|m| mouse.pressed(*m))
            || gamepads.iter().any(|gp| b.gamepad.iter().any(|gb| gp.pressed(*gb)))
    }

    fn just_pressed(
        &self,
        action: Action,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        gamepads: &Query<&Gamepad>,
    ) -> bool {
        let b = self.get(action);
        b.keys.iter().any(|k| keys.just_pressed(*k))
            || b.mouse.iter().any(|m| mouse.just_pressed(*m))
            || gamepads.iter().any(|gp| b.gamepad.iter().any(|gb| gp.just_pressed(*gb)))
    }
}

#[derive(Resource)]
struct DayNightCycle {
    time_of_day: f32, // 0.0..1.0 (0.0 = midnight, 0.25 = sunrise, 0.5 = noon, 0.75 = sunset)
}

#[derive(Component)]
struct SunLight;

#[derive(Component)]
struct Cloud {
    speed: f32,
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum PlayerState {
    Ground,
    Airborne,
    Swinging,
    WallRun,
    WallCrawl,
}

#[derive(Component)]
struct Player {
    velocity: Vec3,
    state: PlayerState,
    radius: f32,
    jump_charge: f32,
    is_charging_jump: bool,
    web_points: Vec<Vec3>,
    web_length: f32,
    wall_normal: Vec3,
    wall_run_timer: f32,
    crawl_dir: Vec3,
    anim_time: f32,
}

#[derive(Component)]
struct HumanoidRig {
    pelvis: Entity,
    torso: Entity,
    head: Entity,
    l_upper_arm: Entity,
    l_forearm: Entity,
    r_upper_arm: Entity,
    r_forearm: Entity,
    r_hand: Entity,
    l_thigh: Entity,
    l_shin: Entity,
    r_thigh: Entity,
    r_shin: Entity,
}

#[derive(Component)]
struct PlayerCamera {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(Component)]
struct HudText;

fn setup_city(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut city: ResMut<CityBuildings>,
) {
    commands.spawn((
        DirectionalLight {
            illuminance: 24_000.0,
            shadows_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            maximum_distance: 320.0,
            num_cascades: 4,
            ..default()
        }
        .build(),
        Transform::from_xyz(80.0, 150.0, 60.0).looking_at(Vec3::ZERO, Vec3::Y),
        SunLight,
    ));

    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(900.0, 900.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.15, 0.16, 0.18),
            perceptual_roughness: 0.9,
            ..default()
        })),
    ));

    let mut rng = rand::thread_rng();
    let grid_size = 7;
    let spacing = 42.0;

    for gx in -grid_size..=grid_size {
        for gz in -grid_size..=grid_size {
            if gx == 0 && gz == 0 {
                continue;
            }

            let width = rng.gen_range(14.0..26.0);
            let depth = rng.gen_range(14.0..26.0);
            let height = rng.gen_range(35.0..130.0);

            let cx = gx as f32 * spacing + rng.gen_range(-4.0..4.0);
            let cz = gz as f32 * spacing + rng.gen_range(-4.0..4.0);
            let cy = height * 0.5;

            let min = Vec3::new(cx - width * 0.5, 0.0, cz - depth * 0.5);
            let max = Vec3::new(cx + width * 0.5, height, cz + depth * 0.5);
            city.aabbs.push(Aabb { min, max });

            let shade = rng.gen_range(0.22..0.48);
            let blue_tint = rng.gen_range(0.0..0.12);
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(width, height, depth))),
                MeshMaterial3d(materials.add(StandardMaterial {
                    base_color: Color::srgb(shade, shade + 0.02, shade + blue_tint),
                    perceptual_roughness: 0.6,
                    metallic: 0.2,
                    ..default()
                })),
                Transform::from_xyz(cx, cy, cz),
            ));
        }
    }
}

fn setup_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut rng = rand::thread_rng();
    let cloud_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.95, 0.97, 1.0, 0.92),
        perceptual_roughness: 1.0,
        unlit: false,
        ..default()
    });
    let puff_mesh = meshes.add(Cuboid::new(1.0, 1.0, 1.0));

    for _ in 0..32 {
        let cx = rng.gen_range(-380.0..380.0);
        let cy = rng.gen_range(185.0..235.0);
        let cz = rng.gen_range(-380.0..380.0);
        let speed = rng.gen_range(2.5..6.5);

        commands
            .spawn((
                Transform::from_xyz(cx, cy, cz),
                Visibility::default(),
                Cloud { speed },
            ))
            .with_children(|parent| {
                let puffs = rng.gen_range(3..6);
                for _ in 0..puffs {
                    let ox = rng.gen_range(-16.0..16.0);
                    let oy = rng.gen_range(-2.5..3.0);
                    let oz = rng.gen_range(-12.0..12.0);
                    let sx = rng.gen_range(18.0..36.0);
                    let sy = rng.gen_range(5.0..10.0);
                    let sz = rng.gen_range(14.0..28.0);
                    parent.spawn((
                        Mesh3d(puff_mesh.clone()),
                        MeshMaterial3d(cloud_mat.clone()),
                        Transform::from_xyz(ox, oy, oz).with_scale(Vec3::new(sx, sy, sz)),
                        NotShadowCaster,
                    ));
                }
            });
    }
}

fn setup_player(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let primary_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.85, 0.85, 0.16),
        perceptual_roughness: 0.45,
        ..default()
    });
    let secondary_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.48, 0.18, 0.48),
        perceptual_roughness: 0.55,
        ..default()
    });
    let eye_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        emissive: LinearRgba::rgb(0.8, 0.85, 1.0),
        ..default()
    });

    let pelvis_mesh = meshes.add(Cuboid::new(0.32, 0.18, 0.22));
    let torso_mesh = meshes.add(Cuboid::new(0.38, 0.48, 0.24));
    let head_mesh = meshes.add(Sphere::new(0.16));
    let eye_mesh = meshes.add(Cuboid::new(0.08, 0.05, 0.05));
    let upper_arm_mesh = meshes.add(Capsule3d::new(0.065, 0.24));
    let forearm_mesh = meshes.add(Capsule3d::new(0.055, 0.22));
    let hand_mesh = meshes.add(Sphere::new(0.06));
    let thigh_mesh = meshes.add(Capsule3d::new(0.085, 0.30));
    let shin_mesh = meshes.add(Capsule3d::new(0.07, 0.30));

    let mut pelvis_e = Entity::PLACEHOLDER;
    let mut torso_e = Entity::PLACEHOLDER;
    let mut head_e = Entity::PLACEHOLDER;
    let mut l_ua_e = Entity::PLACEHOLDER;
    let mut l_fa_e = Entity::PLACEHOLDER;
    let mut r_ua_e = Entity::PLACEHOLDER;
    let mut r_fa_e = Entity::PLACEHOLDER;
    let mut r_hand_e = Entity::PLACEHOLDER;
    let mut l_th_e = Entity::PLACEHOLDER;
    let mut l_sh_e = Entity::PLACEHOLDER;
    let mut r_th_e = Entity::PLACEHOLDER;
    let mut r_sh_e = Entity::PLACEHOLDER;

    let root = commands
        .spawn((
            Transform::from_xyz(0.0, 2.0, 0.0),
            Visibility::default(),
            Player {
                velocity: Vec3::ZERO,
                state: PlayerState::Ground,
                radius: 0.55,
                jump_charge: 0.0,
                is_charging_jump: false,
                web_points: Vec::new(),
                web_length: 0.0,
                wall_normal: Vec3::Z,
                wall_run_timer: 0.0,
                crawl_dir: Vec3::Y,
                anim_time: 0.0,
            },
        ))
        .with_children(|root_b| {
            pelvis_e = root_b
                .spawn((
                    Mesh3d(pelvis_mesh),
                    MeshMaterial3d(secondary_mat.clone()),
                    Transform::from_xyz(0.0, 0.25, 0.0),
                ))
                .with_children(|pelvis_b| {
                    // Torso
                    torso_e = pelvis_b
                        .spawn((
                            Mesh3d(torso_mesh),
                            MeshMaterial3d(primary_mat.clone()),
                            Transform::from_xyz(0.0, 0.30, 0.0),
                        ))
                        .with_children(|torso_b| {
                            // Head
                            head_e = torso_b
                                .spawn((
                                    Mesh3d(head_mesh),
                                    MeshMaterial3d(primary_mat.clone()),
                                    Transform::from_xyz(0.0, 0.38, 0.0),
                                ))
                                .with_children(|head_b| {
                                    head_b.spawn((
                                        Mesh3d(eye_mesh.clone()),
                                        MeshMaterial3d(eye_mat.clone()),
                                        Transform::from_xyz(-0.06, 0.02, -0.14),
                                    ));
                                    head_b.spawn((
                                        Mesh3d(eye_mesh),
                                        MeshMaterial3d(eye_mat),
                                        Transform::from_xyz(0.06, 0.02, -0.14),
                                    ));
                                })
                                .id();

                            // Left Arm
                            l_ua_e = torso_b
                                .spawn((
                                    Transform::from_xyz(-0.25, 0.20, 0.0),
                                    Visibility::default(),
                                ))
                                .with_children(|ua_b| {
                                    ua_b.spawn((
                                        Mesh3d(upper_arm_mesh.clone()),
                                        MeshMaterial3d(primary_mat.clone()),
                                        Transform::from_xyz(0.0, -0.14, 0.0),
                                    ));
                                    l_fa_e = ua_b
                                        .spawn((
                                            Transform::from_xyz(0.0, -0.28, 0.0),
                                            Visibility::default(),
                                        ))
                                        .with_children(|fa_b| {
                                            fa_b.spawn((
                                                Mesh3d(forearm_mesh.clone()),
                                                MeshMaterial3d(secondary_mat.clone()),
                                                Transform::from_xyz(0.0, -0.13, 0.0),
                                            ));
                                        })
                                        .id();
                                })
                                .id();

                            // Right Arm
                            r_ua_e = torso_b
                                .spawn((
                                    Transform::from_xyz(0.25, 0.20, 0.0),
                                    Visibility::default(),
                                ))
                                .with_children(|ua_b| {
                                    ua_b.spawn((
                                        Mesh3d(upper_arm_mesh),
                                        MeshMaterial3d(primary_mat.clone()),
                                        Transform::from_xyz(0.0, -0.14, 0.0),
                                    ));
                                    r_fa_e = ua_b
                                        .spawn((
                                            Transform::from_xyz(0.0, -0.28, 0.0),
                                            Visibility::default(),
                                        ))
                                        .with_children(|fa_b| {
                                            fa_b.spawn((
                                                Mesh3d(forearm_mesh),
                                                MeshMaterial3d(secondary_mat.clone()),
                                                Transform::from_xyz(0.0, -0.13, 0.0),
                                            ));
                                            r_hand_e = fa_b
                                                .spawn((
                                                    Mesh3d(hand_mesh),
                                                    MeshMaterial3d(primary_mat.clone()),
                                                    Transform::from_xyz(0.0, -0.27, 0.0),
                                                ))
                                                .id();
                                        })
                                        .id();
                                })
                                .id();
                        })
                        .id();

                    // Left Leg
                    l_th_e = pelvis_b
                        .spawn((
                            Transform::from_xyz(-0.11, -0.06, 0.0),
                            Visibility::default(),
                        ))
                        .with_children(|th_b| {
                            th_b.spawn((
                                Mesh3d(thigh_mesh.clone()),
                                MeshMaterial3d(secondary_mat.clone()),
                                Transform::from_xyz(0.0, -0.19, 0.0),
                            ));
                            l_sh_e = th_b
                                .spawn((
                                    Transform::from_xyz(0.0, -0.38, 0.0),
                                    Visibility::default(),
                                ))
                                .with_children(|sh_b| {
                                    sh_b.spawn((
                                        Mesh3d(shin_mesh.clone()),
                                        MeshMaterial3d(primary_mat.clone()),
                                        Transform::from_xyz(0.0, -0.18, 0.0),
                                    ));
                                })
                                .id();
                        })
                        .id();

                    // Right Leg
                    r_th_e = pelvis_b
                        .spawn((
                            Transform::from_xyz(0.11, -0.06, 0.0),
                            Visibility::default(),
                        ))
                        .with_children(|th_b| {
                            th_b.spawn((
                                Mesh3d(thigh_mesh),
                                MeshMaterial3d(secondary_mat),
                                Transform::from_xyz(0.0, -0.19, 0.0),
                            ));
                            r_sh_e = th_b
                                .spawn((
                                    Transform::from_xyz(0.0, -0.38, 0.0),
                                    Visibility::default(),
                                ))
                                .with_children(|sh_b| {
                                    sh_b.spawn((
                                        Mesh3d(shin_mesh),
                                        MeshMaterial3d(primary_mat),
                                        Transform::from_xyz(0.0, -0.18, 0.0),
                                    ));
                                })
                                .id();
                        })
                        .id();
                })
                .id();
        })
        .id();

    commands.entity(root).insert(HumanoidRig {
        pelvis: pelvis_e,
        torso: torso_e,
        head: head_e,
        l_upper_arm: l_ua_e,
        l_forearm: l_fa_e,
        r_upper_arm: r_ua_e,
        r_forearm: r_fa_e,
        r_hand: r_hand_e,
        l_thigh: l_th_e,
        l_shin: l_sh_e,
        r_thigh: r_th_e,
        r_shin: r_sh_e,
    });

    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 70.0_f32.to_radians(),
            ..default()
        }),
        Transform::from_xyz(0.0, 5.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        PlayerCamera {
            yaw: 0.0,
            pitch: -0.25,
            distance: 7.5,
        },
    ));
}

fn setup_ui(mut commands: Commands) {
    commands.spawn((
        Text::new("Initializing..."),
        TextFont {
            font_size: 18.0,
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(12.0),
            left: Val::Px(14.0),
            ..default()
        },
        HudText,
    ));
}

fn grab_cursor(mut q_window: Query<&mut Window, With<PrimaryWindow>>) {
    if let Ok(mut window) = q_window.get_single_mut() {
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
    }
}

fn handle_cursor_toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    bindings: Res<InputBindings>,
    mut q_window: Query<&mut Window, With<PrimaryWindow>>,
) {
    if bindings.just_pressed(Action::ToggleCursor, &keys, &mouse, &gamepads) {
        if let Ok(mut window) = q_window.get_single_mut() {
            let locked = window.cursor_options.grab_mode == CursorGrabMode::Locked;
            window.cursor_options.grab_mode = if locked {
                CursorGrabMode::None
            } else {
                CursorGrabMode::Locked
            };
            window.cursor_options.visible = locked;
        }
    }
}

fn camera_look(
    time: Res<Time>,
    mut motion_evr: EventReader<MouseMotion>,
    mut q_cam: Query<&mut PlayerCamera>,
    gamepads: Query<&Gamepad>,
    q_window: Query<&Window, With<PrimaryWindow>>,
) {
    let mut cam = q_cam.single_mut();
    if let Ok(window) = q_window.get_single() {
        if window.cursor_options.grab_mode == CursorGrabMode::Locked {
            let sensitivity = 0.0025;
            for ev in motion_evr.read() {
                cam.yaw -= ev.delta.x * sensitivity;
                cam.pitch = (cam.pitch - ev.delta.y * sensitivity).clamp(-1.35, 1.25);
            }
        }
    }

    let stick_sens = 2.6 * time.delta_secs();
    for gp in &gamepads {
        let stick = gp.right_stick();
        if stick.length() > 0.12 {
            cam.yaw -= stick.x * stick_sens;
            cam.pitch = (cam.pitch + stick.y * stick_sens).clamp(-1.35, 1.25);
        }
    }
}

fn update_day_night_cycle(
    time: Res<Time>,
    mut cycle: ResMut<DayNightCycle>,
    mut q_sun: Query<(&mut Transform, &mut DirectionalLight), With<SunLight>>,
    mut clear_color: ResMut<ClearColor>,
    mut ambient: ResMut<AmbientLight>,
) {
    cycle.time_of_day = (cycle.time_of_day + time.delta_secs() / DAY_DURATION) % 1.0;

    // 0.0 = midnight (-90 deg), 0.25 = sunrise (0 deg), 0.5 = noon (+90 deg), 0.75 = sunset (180 deg)
    let angle = (cycle.time_of_day - 0.25) * std::f32::consts::TAU;
    let sun_dir = Vec3::new(angle.cos(), angle.sin(), 0.35).normalize();
    let elevation = sun_dir.y;

    let (mut sun_tf, mut sun_light) = q_sun.single_mut();

    if elevation > -0.05 {
        // Daytime / twilight
        sun_tf.translation = sun_dir * 200.0;
        sun_tf.look_at(Vec3::ZERO, Vec3::Y);

        let day_factor = (elevation / 0.35).clamp(0.0, 1.0);
        sun_light.illuminance = 2_000.0 + day_factor * 24_000.0;
        sun_light.color = Color::srgb(
            1.0,
            0.62 + 0.36 * day_factor,
            0.40 + 0.55 * day_factor,
        );
    } else {
        // Nighttime moonlight from opposite side
        let moon_dir = (-sun_dir).normalize();
        sun_tf.translation = moon_dir * 200.0;
        sun_tf.look_at(Vec3::ZERO, Vec3::Y);
        sun_light.illuminance = 1_200.0;
        sun_light.color = Color::srgb(0.45, 0.55, 0.85);
    }

    // Sky & ambient lighting transitions
    let sky_day = Vec3::new(0.42, 0.70, 0.96);
    let sky_horizon = Vec3::new(0.92, 0.52, 0.32);
    let sky_night = Vec3::new(0.03, 0.05, 0.11);

    let sky_rgb = if elevation > 0.22 {
        sky_day
    } else if elevation > -0.08 {
        let t = ((elevation + 0.08) / 0.30).clamp(0.0, 1.0);
        if t < 0.5 {
            sky_night.lerp(sky_horizon, t * 2.0)
        } else {
            sky_horizon.lerp(sky_day, (t - 0.5) * 2.0)
        }
    } else {
        sky_night
    };

    clear_color.0 = Color::srgb(sky_rgb.x, sky_rgb.y, sky_rgb.z);
    let amb_factor = ((elevation + 0.15) / 0.5).clamp(0.0, 1.0);
    ambient.brightness = 90.0 + amb_factor * 320.0;
    ambient.color = Color::srgb(
        0.55 + 0.45 * amb_factor,
        0.60 + 0.40 * amb_factor,
        0.75 + 0.25 * amb_factor,
    );
}

fn update_clouds(time: Res<Time>, mut q_clouds: Query<(&mut Transform, &Cloud)>) {
    let dt = time.delta_secs();
    for (mut tf, cloud) in &mut q_clouds {
        tf.translation.x += cloud.speed * dt;
        if tf.translation.x > 400.0 {
            tf.translation.x = -400.0;
        }
    }
}

/// Searches for the nearest swingable point within ±70° horizontally of `move_dir`
/// and angled upward so swinging arcs stay above ground.
fn find_swing_anchor(
    origin: Vec3,
    move_dir: Vec3,
    aabbs: &[Aabb],
) -> Option<(f32, Vec3)> {
    let max_web_range = 115.0;
    let base_dir = Vec3::new(move_dir.x, 0.0, move_dir.z).normalize_or_zero();
    if base_dir == Vec3::ZERO {
        return None;
    }

    let mut best_score = f32::MAX;
    let mut best_hit: Option<(f32, Vec3)> = None;

    // 9 yaw steps across -70° to +70°, 5 pitch steps from 12° to 62°
    let yaw_steps = 9;
    let pitch_steps = 5;
    let max_yaw = 70.0_f32.to_radians();

    for yi in 0..yaw_steps {
        let yf = (yi as f32 / (yaw_steps - 1) as f32) * 2.0 - 1.0; // -1..1
        let yaw_angle = yf * max_yaw;
        let yaw_rot = Quat::from_rotation_y(yaw_angle);
        let horiz_dir = (yaw_rot * base_dir).normalize();
        let right_axis = horiz_dir.cross(Vec3::Y).normalize_or_zero();

        for pi in 0..pitch_steps {
            let pf = pi as f32 / (pitch_steps - 1) as f32;
            let pitch_angle = (12.0 + pf * 50.0).to_radians();
            let pitch_rot = Quat::from_axis_angle(right_axis, pitch_angle);
            let ray_dir = (pitch_rot * horiz_dir).normalize();

            for b in aabbs {
                if let Some((dist, _normal)) = b.ray_intersect(origin, ray_dir, max_web_range) {
                    if dist > 4.5 {
                        let hit_pos = origin + ray_dir * dist;
                        // Must be above player's feet/waist to form a usable pendulum
                        if hit_pos.y > origin.y + 1.5 {
                            // Bias swing intent strongly upward and forward
                            let height_gain = (hit_pos.y - origin.y).max(0.0);
                            let score = yaw_angle.abs() * 35.0 - height_gain * 0.8 + (dist - 35.0).abs() * 0.25;
                            if score < best_score {
                                best_score = score;
                                best_hit = Some((dist, hit_pos));
                            }
                        }
                    }
                }
            }
        }
    }

    best_hit
}

/// Checks if segment `a -> b` is obstructed by any building AABB, returning the hit AABB index.
fn segment_hits_aabb(a: Vec3, b: Vec3, aabbs: &[Aabb]) -> Option<usize> {
    let diff = b - a;
    let len = diff.length();
    if len < 0.4 {
        return None;
    }
    let dir = diff / len;
    let start = a + dir * 0.18;
    let max_d = len - 0.36;
    if max_d <= 0.05 {
        return None;
    }

    let mut closest_idx = None;
    let mut closest_d = max_d;
    for (idx, aabb) in aabbs.iter().enumerate() {
        if let Some((d, _)) = aabb.ray_intersect(start, dir, closest_d) {
            if d > 0.05 && d < closest_d {
                closest_d = d;
                closest_idx = Some(idx);
            }
        }
    }
    closest_idx
}

fn player_movement(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<&Gamepad>,
    bindings: Res<InputBindings>,
    city: Res<CityBuildings>,
    mut q_player: Query<(&mut Transform, &mut Player)>,
    q_cam: Query<&PlayerCamera>,
) {
    let dt = time.delta_secs().min(0.05);
    let (mut transform, mut player) = q_player.single_mut();
    let cam = q_cam.single();

    player.anim_time += dt;
    let cam_forward_flat = Vec3::new(-cam.yaw.sin(), 0.0, -cam.yaw.cos()).normalize_or_zero();
    let cam_right_flat = Vec3::new(cam.yaw.cos(), 0.0, -cam.yaw.sin()).normalize_or_zero();

    let mut input_dir = Vec3::ZERO;
    if keys.pressed(KeyCode::KeyW) {
        input_dir += cam_forward_flat;
    }
    if keys.pressed(KeyCode::KeyS) {
        input_dir -= cam_forward_flat;
    }
    if keys.pressed(KeyCode::KeyD) {
        input_dir += cam_right_flat;
    }
    if keys.pressed(KeyCode::KeyA) {
        input_dir -= cam_right_flat;
    }
    for gp in &gamepads {
        let stick = gp.left_stick();
        if stick.length() > 0.12 {
            input_dir += cam_forward_flat * stick.y + cam_right_flat * stick.x;
        }
    }
    input_dir = input_dir.normalize_or_zero();

    let sprinting = bindings.pressed(Action::SprintBoost, &keys, &mouse, &gamepads);
    let swing_just_pressed = bindings.just_pressed(Action::Swing, &keys, &mouse, &gamepads);
    let crawl_just_pressed = bindings.just_pressed(Action::CrawlSprint, &keys, &mouse, &gamepads);
    let jump_pressed = bindings.pressed(Action::Jump, &keys, &mouse, &gamepads);
    let drop_just_pressed = bindings.just_pressed(Action::DropWall, &keys, &mouse, &gamepads);

    // Determine movement direction for web raycasting
    let flat_vel = Vec3::new(player.velocity.x, 0.0, player.velocity.z);
    let move_dir = if input_dir.length_squared() > 0.01 {
        input_dir
    } else if flat_vel.length_squared() > 2.0 {
        flat_vel.normalize()
    } else {
        cam_forward_flat
    };

    // RT is an attach/re-attach action, never a toggle-off action. Releasing RT
    // leaves the current web latched; the next trigger pull can select a new anchor.
    let web_tug = sprinting && swing_just_pressed;
    if swing_just_pressed {
        let origin = transform.translation + Vec3::Y * 0.65;
        if let Some((dist, anchor)) = find_swing_anchor(origin, move_dir, &city.aabbs) {
            let ps = player.state;
            if web_tug {
                // LT + RT is a horizontal web zip. Keep any active swing rope intact.
                let tug_dir = Vec3::new(anchor.x - transform.translation.x, 0.0,
                                        anchor.z - transform.translation.z)
                    .normalize_or_zero();
                if tug_dir.length_squared() > 0.01 {
                    player.velocity += tug_dir * if ps == PlayerState::Swinging { 18.0 } else { 24.0 };
                }
            } else {
                let was_swinging = ps == PlayerState::Swinging;
                player.web_points.clear();
                player.web_points.push(anchor);
                player.web_length = dist.max(4.5);
                if !was_swinging && (ps == PlayerState::Ground || transform.translation.y < 3.0) {
                    player.velocity.y = player.velocity.y.max(13.5);
                    player.velocity += move_dir * 4.5;
                }
                player.state = PlayerState::Swinging;
            }
        }
    }

    // Jump is charged globally, so the same hold/release gesture works while
    // sprinting, climbing, wall-running, airborne, or swinging.
    if jump_pressed {
        player.is_charging_jump = true;
        player.jump_charge = (player.jump_charge + dt * 1.4).min(1.0);
    } else if player.is_charging_jump {
        let charge = player.jump_charge;
        let jump_power = 12.0 + charge * 18.0;
        match player.state {
            PlayerState::WallCrawl | PlayerState::WallRun => {
                let climb_dir = if player.crawl_dir.length_squared() > 0.01 {
                    player.crawl_dir.normalize_or_zero()
                } else {
                    Vec3::Y
                };
                player.velocity = climb_dir * (12.0 + charge * 8.0)
                    + player.wall_normal * (8.0 + charge * 6.0)
                    + Vec3::Y * (4.0 + charge * 4.0);
            }
            PlayerState::Swinging => {
                let anchor = player.web_points.last().copied();
                let radial = anchor.map(|a| (transform.translation - a).normalize_or_zero())
                    .unwrap_or(Vec3::Y);
                let tangent = (player.velocity - radial * player.velocity.dot(radial)).normalize_or_zero();
                player.velocity += Vec3::Y * jump_power + tangent * (8.0 + charge * 8.0);
            }
            _ => {
                player.velocity.y = jump_power;
                player.velocity += move_dir * (if sprinting { 8.0 } else { 3.0 }) * charge;
            }
        }
        player.web_points.clear();
        player.state = PlayerState::Airborne;
        player.is_charging_jump = false;
        player.jump_charge = 0.0;
    }


    let gravity = 28.0;

    match player.state {
        PlayerState::Ground => {
            let max_speed = if sprinting { 22.0 } else { 11.0 };
            let target_vel = input_dir * max_speed;
            let accel = if input_dir.length_squared() > 0.01 { 22.0 } else { 32.0 };
            let t_blend = 1.0 - (-accel * dt).exp();
            player.velocity.x = player.velocity.x.lerp(target_vel.x, t_blend);
            player.velocity.z = player.velocity.z.lerp(target_vel.z, t_blend);
            if input_dir.length_squared() < 0.01 && flat_vel.length_squared() < 0.04 {
                player.velocity.x = 0.0;
                player.velocity.z = 0.0;
            }
            if !player.is_charging_jump {
                player.velocity.y = 0.0;
            }

        }

        PlayerState::Airborne => {
            player.velocity.y -= gravity * dt;
            player.velocity += input_dir * 16.0 * dt;
            player.velocity.x *= 1.0 - 0.15 * dt;
            player.velocity.z *= 1.0 - 0.15 * dt;
        }

        PlayerState::Swinging => {
            player.velocity.y -= gravity * dt;
            player.velocity += input_dir * 12.0 * dt;

            // Web wrapping / unwrapping around building edges
            let hand_pos = transform.translation + Vec3::Y * 0.7;

            if player.web_points.len() >= 2 {
                let prev_anchor = player.web_points[player.web_points.len() - 2];
                let curr_wrap = player.web_points[player.web_points.len() - 1];
                if segment_hits_aabb(prev_anchor, hand_pos, &city.aabbs).is_none() {
                    player.web_points.pop();
                    player.web_length += prev_anchor.distance(curr_wrap);
                }
            }

            if let Some(&curr_anchor) = player.web_points.last() {
                if let Some(hit_idx) = segment_hits_aabb(curr_anchor, hand_pos, &city.aabbs) {
                    let aabb = city.aabbs[hit_idx];
                    let mut best_edge_pt = None;
                    let mut best_edge_dist = f32::MAX;

                    for (e_start, e_end, outward) in aabb.edges() {
                        let (_, pt_on_edge, dist) =
                            closest_point_between_segments(curr_anchor, hand_pos, e_start, e_end);
                        if pt_on_edge.distance(curr_anchor) > 0.35 && dist < best_edge_dist {
                            best_edge_dist = dist;
                            best_edge_pt = Some(pt_on_edge + outward * 0.14);
                        }
                    }

                    if let Some(wrap_pt) = best_edge_pt {
                        let seg_len = curr_anchor.distance(wrap_pt);
                        if seg_len > 0.3 && seg_len < player.web_length - 1.0 {
                            player.web_points.push(wrap_pt);
                            player.web_length = (player.web_length - seg_len).max(2.5);
                        }
                    }
                }
            }

            // Tightened pendulum constraint
            if let Some(&anchor) = player.web_points.last() {
                let safe_len = (anchor.y - 2.2).max(4.5);
                if player.web_length > safe_len {
                    player.web_length = (player.web_length - 14.0 * dt).max(safe_len);
                }

                let to_player = transform.translation - anchor;
                let dist = to_player.length();

                if dist > player.web_length && dist > 1e-4 {
                    let dir = to_player / dist;
                    transform.translation = anchor + dir * player.web_length;
                    let radial_vel = player.velocity.dot(dir);
                    if radial_vel > 0.0 {
                        player.velocity -= dir * radial_vel;
                    }
                }

                if sprinting && !web_tug {
                    let tangent_forward = (cam_forward_flat
                        - to_player.normalize_or_zero()
                            * cam_forward_flat.dot(to_player.normalize_or_zero()))
                    .normalize_or_zero();
                    player.velocity += tangent_forward * 28.0 * dt;
                    player.web_length = (player.web_length - 4.5 * dt).max(4.5);
                }
            }

        }

        PlayerState::WallRun => {
            player.wall_run_timer -= dt;
            let n = player.wall_normal;

            let along_wall = (input_dir - n * input_dir.dot(n)).normalize_or_zero();
            let target_horiz = along_wall * 14.0;
            player.velocity.x = player.velocity.x.lerp(target_horiz.x, 8.0 * dt);
            player.velocity.z = player.velocity.z.lerp(target_horiz.z, 8.0 * dt);

            let pushing_into_wall = -input_dir.dot(n) > 0.25 || keys.pressed(KeyCode::KeyW);
            if pushing_into_wall && player.wall_run_timer > 0.9 {
                player.velocity.y = player.velocity.y.lerp(16.5, 6.0 * dt);
            }

            player.velocity.y -= (gravity * 0.52) * dt;
            player.crawl_dir = player.velocity.normalize_or_zero();

            if drop_just_pressed {
                player.velocity = n * 4.0 + Vec3::Y * 4.0;
                player.state = PlayerState::Airborne;
            } else if !sprinting || player.wall_run_timer <= 0.0 || player.velocity.y < -5.0 {
                player.state = PlayerState::WallCrawl;
            }
        }

        PlayerState::WallCrawl => {
            let n = player.wall_normal;
            let wall_up = Vec3::Y;
            let wall_right = wall_up.cross(n).normalize_or_zero();

            let mut crawl_dir = Vec3::ZERO;
            if keys.pressed(KeyCode::KeyW) {
                crawl_dir += wall_up;
            }
            if keys.pressed(KeyCode::KeyS) {
                crawl_dir -= wall_up;
            }
            if keys.pressed(KeyCode::KeyD) {
                crawl_dir += wall_right;
            }
            if keys.pressed(KeyCode::KeyA) {
                crawl_dir -= wall_right;
            }
            crawl_dir = crawl_dir.normalize_or_zero();
            player.crawl_dir = crawl_dir;

            let crawl_speed = if sprinting { 13.0 } else { 7.0 };
            player.velocity = crawl_dir * crawl_speed;

            if drop_just_pressed {
                player.velocity = n * 3.5;
                player.state = PlayerState::Airborne;
            }
        }
    }

    // Sub-stepped integration & collision resolution to prevent tunneling
    let substeps = 8;
    let sub_dt = dt / substeps as f32;
    let mut touching_wall = false;
    let mut grounded = false;

    for _ in 0..substeps {
        transform.translation += player.velocity * sub_dt;

        if transform.translation.y <= player.radius + 0.02 {
            transform.translation.y = player.radius;
            if player.velocity.y < 0.0 {
                player.velocity.y = 0.0;
            }
            grounded = true;
        }

        for b in &city.aabbs {
            if let Some(normal) = b.resolve_sphere(&mut transform.translation, player.radius) {
                if normal.y > 0.7 {
                    if player.velocity.y < 0.0 {
                        player.velocity.y = 0.0;
                    }
                    grounded = true;
                } else if normal.y.abs() < 0.3 {
                    touching_wall = true;
                    player.wall_normal = normal;

                    let into_wall = player.velocity.dot(normal);
                    if into_wall < 0.0 {
                        player.velocity -= normal * into_wall;
                    }
                }
            }
        }
    }

    if crawl_just_pressed && (player.state == PlayerState::Airborne || player.state == PlayerState::Ground) {
        let mut probe_pos = transform.translation;
        for b in &city.aabbs {
            if let Some(normal) = b.resolve_sphere(&mut probe_pos, player.radius + 0.35) {
                if normal.y.abs() < 0.3 {
                    touching_wall = true;
                    player.wall_normal = normal;
                    if sprinting {
                        player.state = PlayerState::WallRun;
                        player.wall_run_timer = 1.8;
                        let pushing_into_wall = -input_dir.dot(normal) > 0.2 || keys.pressed(KeyCode::KeyW);
                        player.velocity.y = if pushing_into_wall {
                            player.velocity.y.max(18.0)
                        } else {
                            player.velocity.y.max(11.0)
                        };
                    } else {
                        player.state = PlayerState::WallCrawl;
                    }
                    break;
                }
            }
        }
    }

    if grounded && player.state != PlayerState::WallCrawl && player.state != PlayerState::WallRun {
        player.web_points.clear();
        player.state = PlayerState::Ground;
    } else if !grounded && player.state == PlayerState::Ground {
        player.state = PlayerState::Airborne;
    }

    // Keep a small contact tolerance so tiny collision-resolution gaps do not
    // make a latched climb detach/re-attach every frame (the source of wall jitter).
    if player.state == PlayerState::WallCrawl || player.state == PlayerState::WallRun {
        if !touching_wall {
            let mut wall_probe = transform.translation;
            for b in &city.aabbs {
                if let Some(normal) = b.resolve_sphere(&mut wall_probe, player.radius + 0.22) {
                    if normal.y.abs() < 0.3 {
                        touching_wall = true;
                        player.wall_normal = normal;
                        let into_wall = player.velocity.dot(normal);
                        if into_wall < 0.0 {
                            player.velocity -= normal * into_wall;
                        }
                        break;
                    }
                }
            }
        }
    }

    if (player.state == PlayerState::WallCrawl || player.state == PlayerState::WallRun)
        && !touching_wall
    {
        if player.state == PlayerState::WallRun {
            let n = player.wall_normal;
            player.velocity.y = 10.0;
            player.velocity -= n * 6.0;
        }
        player.state = PlayerState::Airborne;
    }

    // Orient player root
    if player.state == PlayerState::WallCrawl || player.state == PlayerState::WallRun {
        // Face toward the wall (-wall_normal)
        let target_rot = Transform::IDENTITY
            .looking_to(-player.wall_normal, Vec3::Y)
            .rotation;
        transform.rotation = transform.rotation.slerp(target_rot, 1.0 - (-15.0 * dt).exp());
    } else {
        let facing = Vec3::new(player.velocity.x, 0.0, player.velocity.z);
        if facing.length_squared() > 1.0 {
            let target_rot = Transform::IDENTITY
                .looking_to(facing.normalize(), Vec3::Y)
                .rotation;
            let turn_t = 1.0 - (-12.0 * dt).exp();
            transform.rotation = transform.rotation.slerp(target_rot, turn_t);
        }
    }
}

fn animate_humanoid(
    q_player: Query<(&Transform, &Player, &HumanoidRig)>,
    mut q_transforms: Query<&mut Transform, Without<Player>>,
) {
    let (p_tf, player, rig) = q_player.single();
    let t = player.anim_time;
    let speed = Vec3::new(player.velocity.x, 0.0, player.velocity.z).length();

    // Reset defaults
    let mut pelvis_pos = Vec3::new(0.0, 0.25, 0.0);
    let mut pelvis_rot = Quat::IDENTITY;
    let mut torso_pitch = 0.0_f32;
    let mut l_ua_rot = Quat::IDENTITY;
    let mut l_fa_rot = Quat::IDENTITY;
    let mut r_ua_rot = Quat::IDENTITY;
    let mut r_fa_rot = Quat::IDENTITY;
    let mut l_th_rot = Quat::IDENTITY;
    let mut l_sh_rot = Quat::IDENTITY;
    let mut r_th_rot = Quat::IDENTITY;
    let mut r_sh_rot = Quat::IDENTITY;

    match player.state {
        PlayerState::Ground => {
            if player.is_charging_jump {
                let c = player.jump_charge;
                pelvis_pos.y = 0.25 - 0.22 * c;
                torso_pitch = -0.45 * c;
                l_th_rot = Quat::from_rotation_x(0.85 * c);
                l_sh_rot = Quat::from_rotation_x(-1.35 * c);
                r_th_rot = Quat::from_rotation_x(0.85 * c);
                r_sh_rot = Quat::from_rotation_x(-1.35 * c);
                l_ua_rot = Quat::from_rotation_x(-0.5 * c);
                r_ua_rot = Quat::from_rotation_x(-0.5 * c);
            } else if speed > 0.8 {
                let stride_freq = (speed * 0.75).clamp(4.0, 14.0);
                let phase = t * stride_freq;
                let amp = (speed / 18.0).clamp(0.25, 1.05);
                let swing = phase.sin() * amp;

                torso_pitch = -0.18 * amp;
                pelvis_pos.y = 0.25 + (phase * 2.0).sin().abs() * 0.05 * amp;

                l_th_rot = Quat::from_rotation_x(swing);
                r_th_rot = Quat::from_rotation_x(-swing);
                l_sh_rot = Quat::from_rotation_x((-swing.max(0.0)) * 0.9 - 0.15);
                r_sh_rot = Quat::from_rotation_x((-(-swing).max(0.0)) * 0.9 - 0.15);

                l_ua_rot = Quat::from_rotation_x(-swing * 0.85);
                r_ua_rot = Quat::from_rotation_x(swing * 0.85);
                l_fa_rot = Quat::from_rotation_x(0.65);
                r_fa_rot = Quat::from_rotation_x(0.65);
            } else {
                // Idle breathing
                let breathe = (t * 2.2).sin() * 0.03;
                torso_pitch = breathe;
                l_ua_rot = Quat::from_rotation_z(-0.12);
                r_ua_rot = Quat::from_rotation_z(0.12);
            }
        }

        PlayerState::Airborne => {
            torso_pitch = -0.25;
            l_th_rot = Quat::from_rotation_x(0.45);
            l_sh_rot = Quat::from_rotation_x(-0.75);
            r_th_rot = Quat::from_rotation_x(0.20);
            r_sh_rot = Quat::from_rotation_x(-0.45);
            l_ua_rot = Quat::from_rotation_z(-0.55) * Quat::from_rotation_x(0.3);
            r_ua_rot = Quat::from_rotation_z(0.55) * Quat::from_rotation_x(0.3);
        }

        PlayerState::Swinging => {
            torso_pitch = -0.30;
            // Tuck legs dynamically
            l_th_rot = Quat::from_rotation_x(0.75);
            l_sh_rot = Quat::from_rotation_x(-1.1);
            r_th_rot = Quat::from_rotation_x(0.45);
            r_sh_rot = Quat::from_rotation_x(-0.8);

            // Left arm balances out
            l_ua_rot = Quat::from_rotation_z(-0.6) * Quat::from_rotation_x(-0.3);

            // Right arm aims directly toward current web anchor in local space
            if let Some(&anchor) = player.web_points.last() {
                let local_dir = (p_tf.rotation.inverse() * (anchor - p_tf.translation)).normalize_or_zero();
                if local_dir.length_squared() > 0.01 {
                    r_ua_rot = Quat::from_rotation_arc(Vec3::NEG_Y, local_dir);
                }
            }
        }

        PlayerState::WallCrawl => {
            let moving = player.crawl_dir.length_squared() > 0.01;
            let phase = if moving { t * 9.0 } else { 0.0 };
            let s = phase.sin() * 0.55;
            pelvis_rot = Quat::from_rotation_x(0.15);
            torso_pitch = 0.05;
            l_ua_rot = Quat::from_rotation_x(1.5 + s) * Quat::from_rotation_z(-0.25);
            r_ua_rot = Quat::from_rotation_x(1.5 - s) * Quat::from_rotation_z(0.25);
            l_fa_rot = Quat::from_rotation_x(0.5);
            r_fa_rot = Quat::from_rotation_x(0.5);
            l_th_rot = Quat::from_rotation_x(0.5 - s * 0.7);
            r_th_rot = Quat::from_rotation_x(0.5 + s * 0.7);
            l_sh_rot = Quat::from_rotation_x(-0.8);
            r_sh_rot = Quat::from_rotation_x(-0.8);
        }

        PlayerState::WallRun => {
            let phase = t * 14.0;
            let s = phase.sin() * 0.9;
            pelvis_rot = Quat::from_rotation_x(0.22);
            torso_pitch = 0.25;
            l_th_rot = Quat::from_rotation_x(s);
            r_th_rot = Quat::from_rotation_x(-s);
            l_sh_rot = Quat::from_rotation_x(-0.55);
            r_sh_rot = Quat::from_rotation_x(-0.55);
            l_ua_rot = Quat::from_rotation_x(-s * 0.8) * Quat::from_rotation_z(-0.18);
            r_ua_rot = Quat::from_rotation_x(s * 0.8) * Quat::from_rotation_z(0.18);
            l_fa_rot = Quat::from_rotation_x(0.75);
            r_fa_rot = Quat::from_rotation_x(0.75);
        }
    }

    if let Ok(mut tf) = q_transforms.get_mut(rig.pelvis) {
        tf.translation = tf.translation.lerp(pelvis_pos, 0.35);
        tf.rotation = tf.rotation.slerp(pelvis_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.torso) {
        tf.rotation = tf.rotation.slerp(Quat::from_rotation_x(torso_pitch), 0.3);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.head) {
        tf.rotation = tf.rotation.slerp(Quat::from_rotation_x(-torso_pitch * 0.5), 0.3);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.l_upper_arm) {
        tf.rotation = tf.rotation.slerp(l_ua_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.l_forearm) {
        tf.rotation = tf.rotation.slerp(l_fa_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.r_upper_arm) {
        tf.rotation = tf.rotation.slerp(r_ua_rot, 0.45);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.r_forearm) {
        tf.rotation = tf.rotation.slerp(r_fa_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.l_thigh) {
        tf.rotation = tf.rotation.slerp(l_th_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.l_shin) {
        tf.rotation = tf.rotation.slerp(l_sh_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.r_thigh) {
        tf.rotation = tf.rotation.slerp(r_th_rot, 0.35);
    }
    if let Ok(mut tf) = q_transforms.get_mut(rig.r_shin) {
        tf.rotation = tf.rotation.slerp(r_sh_rot, 0.35);
    }
}

fn update_camera(
    time: Res<Time>,
    q_player: Query<(&Transform, &Player), Without<PlayerCamera>>,
    mut q_cam: Query<(&mut Transform, &PlayerCamera, &mut Projection)>,
) {
    let (p_tf, player) = q_player.single();
    let (mut c_tf, cam, mut proj) = q_cam.single_mut();

    let dt = time.delta_secs();
    let offset = Quat::from_euler(EulerRot::YXZ, cam.yaw, cam.pitch, 0.0)
        * Vec3::new(0.0, 1.2, cam.distance);
    let desired_pos = p_tf.translation + offset;
    let cam_t = 1.0 - (-22.0 * dt).exp();
    c_tf.translation = c_tf.translation.lerp(desired_pos, cam_t);
    c_tf.look_at(p_tf.translation + Vec3::Y * 0.8, Vec3::Y);

    if let Projection::Perspective(ref mut persp) = *proj {
        let speed = player.velocity.length();
        let target_fov = (70.0 + (speed - 12.0).max(0.0) * 0.7).min(100.0).to_radians();
        persp.fov = persp.fov + (target_fov - persp.fov) * (1.0 - (-8.0 * dt).exp());
    }
}

fn draw_web_gizmo(
    mut gizmos: Gizmos,
    q_player: Query<(&Transform, &Player, &HumanoidRig)>,
    q_global: Query<&GlobalTransform>,
) {
    let (tf, player, rig) = q_player.single();
    if player.web_points.is_empty() {
        return;
    }

    let hand_pos = q_global
        .get(rig.r_hand)
        .map(|g| g.translation())
        .unwrap_or(tf.translation + Vec3::Y * 0.7);

    // Draw wrapped segments
    for i in 0..player.web_points.len() - 1 {
        gizmos.line(player.web_points[i], player.web_points[i + 1], Color::WHITE);
    }
    // Draw final segment to player's hand
    if let Some(&last) = player.web_points.last() {
        gizmos.line(last, hand_pos, Color::WHITE);
    }
}

fn update_hud(
    q_player: Query<&Player>,
    cycle: Res<DayNightCycle>,
    bindings: Res<InputBindings>,
    mut q_hud: Query<&mut Text, With<HudText>>,
) {
    let player = q_player.single();
    let mut text = q_hud.single_mut();
    let speed = player.velocity.length();
    let charge_pct = (player.jump_charge * 100.0) as i32;
    let total_mins = (cycle.time_of_day * 24.0 * 60.0) as i32;
    let hours = total_mins / 60;
    let mins = total_mins % 60;

    let swing_k = bindings.get(Action::Swing).hud_hint;
    let sprint_k = bindings.get(Action::SprintBoost).hud_hint;
    let crawl_k = bindings.get(Action::CrawlSprint).hud_hint;
    let jump_k = bindings.get(Action::Jump).hud_hint;
    let cursor_k = bindings.get(Action::ToggleCursor).hud_hint;

    **text = format!(
        "State: {:?} | Speed: {:.1} m/s | Jump Charge: {}% | Time: {:02}:{:02} | Wraps: {}\n\
         WASD/L-Stick: Move | {}: Sprint/Boost | {}: Latch Swing | {}: Latch Climb (+Sprint=WallSprint) | {}: Jump | {}: Cursor",
        player.state,
        speed,
        charge_pct,
        hours,
        mins,
        player.web_points.len().saturating_sub(1),
        sprint_k,
        swing_k,
        crawl_k,
        jump_k,
        cursor_k,
    );
}