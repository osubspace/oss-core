//! Weapons against ships: the hit test at the very edge of a ship's box, which
//! ships a shot hits, volleys, proximity bombs, and a shot made by the client that
//! fired it against the same shot made by another client from its report.
//!
//! The rule is the original client's, as nullspace (MIT) has it in
//! `WeaponManager::Simulate`, `FireWeapons` and `GenerateWeapon`: a weapon's box
//! of half-size 4 px against a ship's of half-size `Ship:Radius` (0 meaning 14),
//! both centred on whole pixels, with the ship's right and bottom edges inside
//! and the weapon's outside. So a shot `dx` whole pixels from a ship's centre
//! touches it when `-(r + 3) <= dx <= r + 4`, on both axes.

use crate::fixed::{ENERGY_SCALE, POS_SCALE};
use crate::*;

/// Stock settings without spawn prizes or random damage.
fn bare() -> ArenaSettings {
    let mut s = ArenaSettings::default();
    for ship in &mut s.ships {
        ship.initial_bounty = 0;
    }
    s.exact_damage = true;
    s
}

fn world(s: ArenaSettings) -> World {
    let mut w = World::new(TileMap::empty(), s, 1);
    w.prize_seed = 0;
    w
}

const FULL: i32 = 100_000 * 1000;

/// The damage done to ship `id` in `events`.
fn damage_to(events: &[Event], id: u16) -> u32 {
    events
        .iter()
        .map(|e| match *e {
            Event::ShipHit { ship, damage, .. } if ship == id => damage,
            _ => 0,
        })
        .sum()
}

/// A world with one ship, of type 1 with `Ship:Radius` `radius`, on freq 1.
fn target(radius: u16) -> World {
    let mut s = bare();
    s.ships[1].radius = radius;
    let mut w = world(s);
    w.add_ship(2, 1, 1);
    w
}

/// Puts the ship at `ship`, full of energy, and a still bullet of freq 0, made
/// last tick, at `shot`, both in position units; steps once; says whether the
/// bullet hit the ship.
fn bullet_hits(w: &mut World, ship: (i64, i64), shot: (i64, i64)) -> bool {
    let t = &mut w.ships[0];
    t.state = ShipState::Alive;
    t.pos = Pos::new(ship.0, ship.1);
    t.prev_pos = t.pos;
    t.vel = Vel::default();
    t.energy = FULL;
    w.projectiles.clear();
    let (x, y) = shot;
    let end = w.tick.wrapping_add(100);
    let mut pr = w.new_projectile(
        9,
        0,
        ProjectileKind::Bullet,
        0,
        Pos::new(x, y),
        Vel::default(),
        end,
    );
    pr.spawn_tick = w.tick.wrapping_sub(1);
    w.projectiles.push(pr);
    let ev = w.step(&[]);
    let exploded = ev.iter().any(|e| matches!(e, Event::Explosion { .. }));
    assert_eq!(exploded, w.projectiles.is_empty(), "a hit ends the bullet");
    assert_eq!(exploded, damage_to(&ev, 2) > 0, "a hit is what does damage");
    exploded
}

fn touches(r: i32, d: i32) -> bool {
    -(r + 3) <= d && d <= r + 4
}

#[test]
fn the_edge_of_the_box_on_each_side_and_corner() {
    for (radius, r) in [(0u16, 14i32), (14, 14), (20, 20), (6, 6)] {
        let mut w = target(radius);
        for dx in -(r + 6)..=(r + 6) {
            for dy in [-(r + 4), -(r + 3), 0, r + 4, r + 5] {
                let (sx, sy) = (8000i64, 8000i64);
                let hit = bullet_hits(
                    &mut w,
                    (sx * POS_SCALE, sy * POS_SCALE),
                    ((sx + dx as i64) * POS_SCALE, (sy + dy as i64) * POS_SCALE),
                );
                assert_eq!(
                    hit,
                    touches(r, dx) && touches(r, dy),
                    "radius {radius}, offset ({dx}, {dy})"
                );
            }
        }
    }
}

/// Both centres are taken to whole pixels, cut down, before the boxes are
/// compared: a part of a pixel on either side never moves the edge.
#[test]
fn parts_of_a_pixel_do_not_move_the_edge() {
    let r = 14;
    let last = POS_SCALE - 1; // 0.999999 px
    let mut w = target(0);
    for (ship_part, shot_part) in [(0, 0), (last, 0), (0, last), (last, last)] {
        for d in [-(r + 4), -(r + 3), r + 4, r + 5] {
            for (x, y) in [(true, false), (false, true)] {
                let along = |on: bool, part: i64, d: i64| {
                    (8000 + if on { d } else { 0 }) * POS_SCALE + part
                };
                let hit = bullet_hits(
                    &mut w,
                    (along(x, ship_part, 0), along(y, ship_part, 0)),
                    (along(x, shot_part, d as i64), along(y, shot_part, d as i64)),
                );
                assert_eq!(
                    hit,
                    touches(r, d),
                    "offset {d}, parts {ship_part}/{shot_part}"
                );
            }
        }
    }
}

/// A shot is tested where it is after this tick's move, against each ship where
/// it is after its own: a bullet that would reach the edge this tick hits this
/// tick, not the next.
#[test]
fn a_moving_bullet_hits_on_the_tick_it_reaches_the_edge() {
    let r = 14;
    // 3000 px/10 s is 3 px a tick: from r + 4 + 6 it is at r + 4 + 3 after one
    // tick, outside, and at r + 4 after two, touching.
    let mut w = target(0);
    w.ships[0].pos = Pos::from_pixels(8000, 8000);
    w.ships[0].energy = FULL;
    let end = w.tick.wrapping_add(100);
    let mut pr = w.new_projectile(
        9,
        0,
        ProjectileKind::Bullet,
        0,
        Pos::from_pixels(8000 + r + 4 + 6, 8000),
        Vel::from_wire(-3000, 0),
        end,
    );
    pr.spawn_tick = w.tick.wrapping_sub(1);
    w.projectiles.push(pr);
    let explodes = |ev: &[Event]| ev.iter().any(|e| matches!(e, Event::Explosion { .. }));
    assert!(!explodes(&w.step(&[])), "short of the edge");
    assert!(explodes(&w.step(&[])), "at the edge");
}

/// Every ship is tested, so a shot that touches another ship as well as yours
/// still hits yours, whatever the order of the ships: online, your own is last.
#[test]
fn a_shot_touching_two_ships_hits_yours_whatever_the_order() {
    for yours_first in [false, true] {
        let mut w = world(bare());
        let place_other = |w: &mut World| {
            let other = w.add_remote_ship(5, 0, 1);
            w.set_remote_state(
                other,
                &RemoteState {
                    x: 8000,
                    y: 8000,
                    ..Default::default()
                },
                0,
            );
        };
        if !yours_first {
            place_other(&mut w);
        }
        let me = w.add_ship(1, 0, 1);
        w.ships[me].pos = Pos::from_pixels(8012, 8000);
        w.ships[me].energy = FULL;
        if yours_first {
            place_other(&mut w);
        }
        let end = w.tick.wrapping_add(100);
        let mut pr = w.new_projectile(
            9,
            0,
            ProjectileKind::Bullet,
            0,
            Pos::from_pixels(8006, 8000),
            Vel::default(),
            end,
        );
        pr.spawn_tick = w.tick.wrapping_sub(1);
        w.projectiles.push(pr);
        let ev = w.step(&[ShipInput::default(); 2]);
        assert!(w.projectiles.is_empty());
        assert_eq!(
            damage_to(&ev, 1),
            200,
            "hit for one bullet's damage, yours first: {yours_first}"
        );
    }
}

/// A proximity bomb that senses one ship and touches another explodes: every ship
/// is tested, the first sensed does not end the test.
#[test]
fn a_proximity_bomb_touching_a_ship_explodes_though_another_was_sensed_first() {
    let mut w = world(bare());
    // Sensed (3 tiles of proximity: 40 px) but not touched.
    let far = w.add_remote_ship(5, 0, 1);
    w.set_remote_state(
        far,
        &RemoteState {
            x: 8030,
            y: 8000,
            ..Default::default()
        },
        0,
    );
    let near = w.add_remote_ship(6, 0, 1);
    w.set_remote_state(
        near,
        &RemoteState {
            x: 7990,
            y: 8000,
            ..Default::default()
        },
        0,
    );
    let end = w.tick.wrapping_add(1000);
    let mut pr = w.new_projectile(
        9,
        0,
        ProjectileKind::Bomb,
        0,
        Pos::from_pixels(8000, 8000),
        Vel::default(),
        end,
    );
    pr.proximity = true;
    pr.spawn_tick = w.tick.wrapping_sub(5);
    w.projectiles.push(pr);
    let ev = w.step(&[]);
    assert!(
        ev.iter().any(|e| matches!(
            e,
            Event::Explosion {
                kind: ProjectileKind::Bomb,
                ..
            }
        )),
        "touched, so it goes off now"
    );
}

/// Sensed only, a proximity bomb waits for the target to move away; the distance
/// it watches is measured unrounded, so a move of part of a pixel away sets it
/// off.
#[test]
fn a_sensed_bomb_goes_off_when_the_target_moves_away_by_part_of_a_pixel() {
    let mut w = world(bare());
    let t = w.add_ship(5, 0, 1);
    w.ships[t].pos = Pos::new(8030 * POS_SCALE, 8000 * POS_SCALE);
    w.ships[t].energy = FULL;
    let end = w.tick.wrapping_add(1000);
    let mut pr = w.new_projectile(
        9,
        0,
        ProjectileKind::Bomb,
        0,
        Pos::from_pixels(8000, 8000),
        Vel::default(),
        end,
    );
    pr.proximity = true;
    pr.spawn_tick = w.tick.wrapping_sub(5);
    w.projectiles.push(pr);
    w.step(&[]);
    assert!(w.projectiles[0].prox.is_some(), "sensed");
    w.step(&[]);
    assert_eq!(
        w.projectiles.len(),
        1,
        "still waiting while the target holds"
    );
    w.ships[t].pos.x += POS_SCALE / 2;
    let ev = w.step(&[]);
    assert!(
        ev.iter().any(|e| matches!(e, Event::Explosion { .. })),
        "half a pixel away is away"
    );
}

/// A gun volley (both barrels, multifire) hits once: when one of its bullets
/// hits a ship the rest explode where they are and do no damage.
#[test]
fn a_double_barrel_volley_hits_once() {
    let damage_taken = |double: bool| {
        let mut s = bare();
        s.ships[0].double_barrel = double;
        let mut w = world(s);
        let shooter = w.add_remote_ship(5, 0, 0);
        let me = w.add_ship(1, 3, 1);
        w.ships[me].pos = Pos::from_pixels(8100, 8000);
        w.ships[me].energy = FULL;
        let st = RemoteState {
            x: 8000,
            y: 8000,
            direction: 10,
            ..Default::default()
        };
        w.set_remote_state(shooter, &st, 0);
        let gun = RemoteWeapon {
            kind: RemoteWeaponKind::Bullet,
            level: 0,
            alternate: false,
            shrap: 0,
            shrap_level: 0,
            shrap_bouncing: false,
        };
        w.fire_remote(shooter, &st, 0, gun, &mut Vec::new());
        assert_eq!(w.projectiles.len(), if double { 2 } else { 1 });
        let mut hit_tick = None;
        let mut taken = 0;
        for _ in 0..200 {
            let ev = w.step(&[ShipInput::default(); 2]);
            taken += damage_to(&ev, 1);
            if hit_tick.is_none() && ev.iter().any(|e| matches!(e, Event::Explosion { .. })) {
                hit_tick = Some(w.tick);
                assert!(w.projectiles.is_empty(), "the whole volley ends together");
            }
        }
        assert!(hit_tick.is_some());
        taken
    };
    assert_eq!(damage_taken(false), 200);
    assert_eq!(damage_taken(true), 200, "both barrels touch, one hits");
}

/// A volley ends when one bullet hits, even where the others miss: the bullet
/// that missed explodes where it is.
#[test]
fn a_volley_ends_when_one_bullet_hits() {
    let mut s = bare();
    s.ships[0].double_barrel = true;
    s.ships[3].radius = 4;
    let mut w = world(s);
    let shooter = w.add_remote_ship(5, 0, 0);
    // Small, and in line with one barrel only (10 px either side of the nose).
    let me = w.add_ship(1, 3, 1);
    w.ships[me].pos = Pos::from_pixels(8100, 8010);
    w.ships[me].energy = FULL;
    let st = RemoteState {
        x: 8000,
        y: 8000,
        direction: 10,
        ..Default::default()
    };
    w.set_remote_state(shooter, &st, 0);
    let gun = RemoteWeapon {
        kind: RemoteWeaponKind::Bullet,
        level: 0,
        alternate: false,
        shrap: 0,
        shrap_level: 0,
        shrap_bouncing: false,
    };
    w.fire_remote(shooter, &st, 0, gun, &mut Vec::new());
    let mut explosions = 0;
    for _ in 0..200 {
        let ev = w.step(&[ShipInput::default(); 2]);
        let n = ev
            .iter()
            .filter(|e| matches!(e, Event::Explosion { .. }))
            .count();
        if n > 0 {
            assert_eq!(n, 2, "the hit and the rest of the volley, on one tick");
            explosions += n;
            assert!(w.projectiles.is_empty());
        }
    }
    assert_eq!(explosions, 2);
}

// --- One shot, two clients ----------------------------------------------------------

/// What a ship's position report says about it, as the client sends it.
fn report_of(ship: &Ship) -> RemoteState {
    let p = ship.pos.pixels();
    let v = ship.vel.to_wire();
    RemoteState {
        x: p.x,
        y: p.y,
        x_speed: v.x,
        y_speed: v.y,
        direction: ship.direction(),
        ..Default::default()
    }
}

/// A projectile as two clients must agree on it: place, speed, the ticks it was
/// made on and ends on, whether it is in a volley, its bounces and, unless it
/// bounced before the report arrived, its shrapnel seed.
type Shot = (Pos, Vel, u32, u32, bool, u8, Option<u32>);

/// The projectiles of ship 1, in a stable order.
fn shots(w: &World, seeds: bool) -> Vec<Shot> {
    let mut v: Vec<Shot> = w
        .projectiles
        .iter()
        .filter(|p| p.owner == 1)
        .map(|p| {
            (
                p.pos,
                p.vel,
                p.spawn_tick,
                p.end_tick,
                p.link.is_some(),
                p.bounces_left,
                seeds.then_some(p.rng_seed),
            )
        })
        .collect();
    v.sort_by_key(|s| (s.0.x, s.0.y, s.1.x, s.1.y));
    v
}

/// What the ship fires in [`shooter_and_observer_agree`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fire {
    Gun { double: bool, multi: bool },
    Bomb,
}

/// The firing client makes its own shot where every other client makes it from
/// the report: fired on tick T from where the ship is at the end of T, with its
/// speed then, first moved on T + 1. Another client, given the report `late`
/// ticks after T, makes the shot there and moves it on to now. The two have it
/// at the same place, at the same speed, on every tick after.
fn shooter_and_observer_agree(late: u32, fire: Fire, wall: bool) {
    let (double, multi) = match fire {
        Fire::Gun { double, multi } => (double, multi),
        Fire::Bomb => (false, false),
    };
    let mut s = bare();
    s.ships[0].double_barrel = double;
    let mut cells = vec![0u8; MAP_TILES * MAP_TILES];
    if wall {
        // A wall 16 px ahead: the bullets reach it on their fifth or sixth
        // move, inside the catch-up when the report is 15 ticks late.
        for y in 480..540 {
            cells[y * MAP_TILES + 501] = 1;
        }
    }
    let map = || TileMap::from_cells(&cells);
    let mut shooter = World::new(map(), s.clone(), 1);
    let mut observer = World::new(map(), s, 1);
    shooter.prize_seed = 0;
    observer.prize_seed = 0;

    let me = shooter.add_ship(1, 0, 0);
    {
        let ship = &mut shooter.ships[me];
        ship.pos = Pos::new(8000 * POS_SCALE + 437_000, 8000 * POS_SCALE + 912_000);
        ship.prev_pos = ship.pos;
        ship.vel = Vel::from_wire(1234, -567);
        ship.rotation = 13 * 1000;
        ship.guns = 2;
        ship.bombs = 1;
        ship.shrapnel = 5;
        ship.energy = FULL;
        if multi {
            ship.caps |= cap::MULTIFIRE;
            ship.multifire = true;
        }
        if wall {
            ship.caps |= cap::BOUNCING_BULLETS;
        }
    }
    let remote = observer.add_remote_ship(1, 0, 0);

    let input = ShipInput {
        gun: fire != Fire::Bomb,
        bomb: fire == Fire::Bomb,
        ..Default::default()
    };
    let ev = shooter.step(&[input]);
    let report = report_of(&shooter.ships[me]);
    let weapon = if fire == Fire::Bomb {
        assert!(ev.iter().any(|e| matches!(e, Event::FiredBomb { .. })));
        RemoteWeapon {
            kind: RemoteWeaponKind::Bomb,
            level: 0,
            alternate: false,
            shrap: 5,
            shrap_level: 1,
            shrap_bouncing: false,
        }
    } else {
        assert!(ev.iter().any(|e| matches!(e, Event::FiredGun { .. })));
        assert_eq!(
            shots(&shooter, true).len(),
            [1, 2][double as usize] + [0, 2][multi as usize]
        );
        RemoteWeapon {
            kind: if wall {
                RemoteWeaponKind::BouncingBullet
            } else {
                RemoteWeaponKind::Bullet
            },
            level: 1,
            alternate: multi,
            shrap: 0,
            shrap_level: 0,
            shrap_bouncing: false,
        }
    };
    // An observer that met a wall while catching up seeds shrapnel from the
    // bounced speed, as the original client does; the shooter seeded at launch.
    let seeds = !wall;

    // The observer is at the same tick as the shooter once the report arrives.
    for _ in 0..=late {
        observer.step(&[]);
    }
    for _ in 0..late {
        shooter.step(&[ShipInput::default()]);
    }
    assert_eq!(observer.tick, shooter.tick);
    observer.place_remote(remote, &report, late, 0);
    observer.fire_remote(remote, &report, late, weapon, &mut Vec::new());
    assert_eq!(
        shots(&observer, seeds),
        shots(&shooter, seeds),
        "{fire:?}, {late} ticks late, at the report's arrival"
    );
    let mut bounced = 0;
    for n in 0..60 {
        shooter.step(&[ShipInput::default()]);
        observer.step(&[]);
        assert_eq!(
            shots(&observer, seeds),
            shots(&shooter, seeds),
            "{fire:?}, {late} ticks late, {n} ticks on"
        );
        bounced += shooter
            .projectiles
            .iter()
            .filter(|p| p.owner == 1 && p.vel.x < 0)
            .count();
    }
    if wall {
        assert!(bounced > 0, "the wall was reached");
    }
}

#[test]
fn a_shot_is_where_the_firing_client_has_it_on_every_other_client() {
    let gun = |double, multi| Fire::Gun { double, multi };
    for late in [0, 1, 15] {
        for (fire, wall) in [
            (gun(false, false), false),
            (gun(true, false), false),
            (gun(false, true), false),
            (gun(true, true), false),
            (gun(false, false), true),
            (gun(true, true), true),
            (Fire::Bomb, false),
        ] {
            shooter_and_observer_agree(late, fire, wall);
        }
    }
}

/// A shot that reaches your ship while its report was on the way hits you when
/// the report arrives, as it would have had it arrived at once.
#[test]
fn a_late_shot_hits_what_it_reached_on_the_way() {
    let hit_tick = |late: u32| {
        let mut w = world(bare());
        let shooter = w.add_remote_ship(5, 0, 0);
        let me = w.add_ship(1, 0, 1);
        // 2000 px/10 s is 2 px a tick: coming from the left, the box's edge
        // (r + 3 = 17 px short of the centre) is reached on the 5th tick from
        // 27 px.
        w.ships[me].pos = Pos::from_pixels(8027, 8000);
        w.ships[me].energy = FULL;
        let st = RemoteState {
            x: 8000,
            y: 8000,
            direction: 10,
            ..Default::default()
        };
        for _ in 0..late {
            w.step(&[ShipInput::default(); 2]);
        }
        w.place_remote(shooter, &st, late, 0);
        let gun = RemoteWeapon {
            kind: RemoteWeaponKind::Bullet,
            level: 0,
            alternate: false,
            shrap: 0,
            shrap_level: 0,
            shrap_bouncing: false,
        };
        let fired_on = w.tick.wrapping_sub(late);
        let mut ev = Vec::new();
        w.fire_remote(shooter, &st, late, gun, &mut ev);
        if ev.iter().any(|e| matches!(e, Event::Explosion { .. })) {
            assert_eq!(damage_to(&ev, 1), 200, "and does its damage");
            return 0;
        }
        for _ in 0..100 {
            let ev = w.step(&[ShipInput::default(); 2]);
            if ev.iter().any(|e| matches!(e, Event::Explosion { .. })) {
                assert_eq!(damage_to(&ev, 1), 200, "and does its damage");
                return w.tick.wrapping_sub(fired_on);
            }
        }
        panic!("never hit");
    };
    let on_time = hit_tick(0);
    assert_eq!(on_time, 5);
    assert_eq!(hit_tick(3), on_time, "still on the way");
    assert_eq!(hit_tick(15), 0, "already there: hit on arrival");
}

/// A proximity bomb made on top of an enemy goes off on the tick after its
/// first move, whichever client made it: the sensor delay is skipped on the
/// first move only.
#[test]
fn a_proximity_bomb_fired_on_top_of_an_enemy_goes_off_at_once() {
    let mut s = bare();
    s.bomb_safety = false;
    let mut w = world(s);
    let me = w.add_ship(1, 0, 0);
    w.ships[me].pos = Pos::from_pixels(8000, 8000);
    w.ships[me].bombs = 1;
    w.ships[me].caps |= cap::PROXIMITY;
    w.ships[me].energy = FULL;
    let enemy = w.add_ship(2, 0, 1);
    w.ships[enemy].pos = Pos::from_pixels(8000, 8030);
    w.ships[enemy].energy = FULL;
    let fire = ShipInput {
        bomb: true,
        ..Default::default()
    };
    let ev = w.step(&[fire, ShipInput::default()]);
    assert!(ev.iter().any(|e| matches!(e, Event::FiredBomb { .. })));
    let fired = w.tick;
    let mut went_off = None;
    for _ in 0..300 {
        let ev = w.step(&[ShipInput::default(); 2]);
        if ev.iter().any(|e| {
            matches!(
                e,
                Event::Explosion {
                    kind: ProjectileKind::Bomb,
                    ..
                }
            )
        }) {
            went_off = Some(w.tick.wrapping_sub(fired));
            break;
        }
    }
    assert_eq!(
        went_off,
        Some(2),
        "sensed on its first move, gone on the next"
    );
}

/// A weapon made on tick T with a life of N moves on T + 1 to T + N, made by the
/// client that fired it or by another from its report.
#[test]
fn a_shot_moves_for_its_whole_life() {
    let moves = |remote_late: Option<u32>| {
        let mut s = bare();
        s.bullet_alive_time = 10;
        let mut w = world(s);
        let st = RemoteState {
            x: 8000,
            y: 8000,
            direction: 10,
            ..Default::default()
        };
        let gun = RemoteWeapon {
            kind: RemoteWeaponKind::Bullet,
            level: 0,
            alternate: false,
            shrap: 0,
            shrap_level: 0,
            shrap_bouncing: false,
        };
        let fired_on = match remote_late {
            Some(late) => {
                let r = w.add_remote_ship(1, 0, 0);
                for _ in 0..late {
                    w.step(&[]);
                }
                w.place_remote(r, &st, late, 0);
                w.fire_remote(r, &st, late, gun, &mut Vec::new());
                w.tick.wrapping_sub(late)
            }
            None => {
                let me = w.add_ship(1, 0, 0);
                w.ships[me].pos = Pos::from_pixels(8000, 8000);
                w.ships[me].rotation = 10_000;
                w.ships[me].guns = 1;
                w.step(&[ShipInput {
                    gun: true,
                    ..Default::default()
                }]);
                w.tick
            }
        };
        let start = Pos::from_pixels(8000, 8000).x;
        while let Some(pr) = w.projectiles.first() {
            let moved = (pr.pos.x - start) / (2 * POS_SCALE);
            assert!(w.tick.wrapping_sub(fired_on) <= 50, "never ended");
            w.step(&[]);
            if w.projectiles.is_empty() {
                return (moved, w.tick.wrapping_sub(fired_on));
            }
        }
        panic!("no shot was made")
    };
    // 2000 px/10 s is 2 px a tick: ten moves, and gone on the eleventh tick.
    assert_eq!(moves(None), (10, 11), "your own shot");
    assert_eq!(moves(Some(0)), (10, 11), "a shot reported at once");
    assert_eq!(moves(Some(4)), (10, 11), "a shot reported 4 ticks late");
}

/// A volley that reaches your ship while its report was on the way hits once.
#[test]
fn a_late_volley_hits_once() {
    let mut s = bare();
    s.ships[0].double_barrel = true;
    let mut w = world(s);
    let shooter = w.add_remote_ship(5, 0, 0);
    let me = w.add_ship(1, 0, 1);
    w.ships[me].pos = Pos::from_pixels(8027, 8000);
    w.ships[me].energy = FULL;
    let st = RemoteState {
        x: 8000,
        y: 8000,
        direction: 10,
        ..Default::default()
    };
    for _ in 0..15 {
        w.step(&[ShipInput::default(); 2]);
    }
    w.place_remote(shooter, &st, 15, 0);
    let volley = RemoteWeapon {
        kind: RemoteWeaponKind::Bullet,
        level: 0,
        alternate: true,
        shrap: 0,
        shrap_level: 0,
        shrap_bouncing: false,
    };
    let mut ev = Vec::new();
    w.fire_remote(shooter, &st, 15, volley, &mut ev);
    assert_eq!(damage_to(&ev, 1), 200, "one bullet's damage");
    assert!(w.projectiles.is_empty(), "the whole volley has ended");
}

/// A player standing on a safe tile has no weapons in flight.
#[test]
fn a_shooter_on_a_safe_tile_loses_its_shots() {
    let mut cells = vec![0u8; MAP_TILES * MAP_TILES];
    cells[500 * MAP_TILES + 500] = tile::SAFE;
    let mut w = World::new(TileMap::from_cells(&cells), bare(), 1);
    w.prize_seed = 0;
    let me = w.add_ship(1, 0, 0);
    w.ships[me].pos = Pos::from_pixels(500 * 16 - 40, 500 * 16 + 8);
    w.ships[me].rotation = 20_000;
    w.ships[me].guns = 1;
    w.step(&[ShipInput {
        gun: true,
        ..Default::default()
    }]);
    w.step(&[ShipInput::default()]);
    assert_eq!(w.projectiles.len(), 1);
    w.ships[me].pos = Pos::from_pixels(500 * 16 + 8, 500 * 16 + 8);
    w.step(&[ShipInput::default()]);
    assert!(w.projectiles.is_empty());
}

/// Two shots that are not one volley touch a ship on the same tick and the
/// first kills it: the second flies on, as it would past any dead ship.
#[test]
fn a_shot_flies_on_past_a_ship_killed_on_the_same_tick() {
    let mut w = world(bare());
    let me = w.add_ship(1, 0, 1);
    w.ships[me].pos = Pos::from_pixels(8012, 8000);
    w.ships[me].energy = 10 * ENERGY_SCALE;
    let end = w.tick.wrapping_add(100);
    for owner in [8, 9] {
        let mut pr = w.new_projectile(
            owner,
            0,
            ProjectileKind::Bullet,
            0,
            Pos::from_pixels(8006, 8000),
            Vel::default(),
            end,
        );
        pr.spawn_tick = w.tick.wrapping_sub(1);
        w.projectiles.push(pr);
    }
    let ev = w.step(&[ShipInput::default()]);
    let kills = ev
        .iter()
        .filter(|e| matches!(e, Event::ShipKilled { ship: 1, .. }))
        .count();
    assert_eq!(kills, 1);
    assert_eq!(w.projectiles.len(), 1, "the second shot is still in flight");
}

/// A player who leaves takes every shot of theirs still in flight with them.
#[test]
fn a_player_who_leaves_takes_their_shots() {
    let mut w = world(bare());
    let shooter = w.add_remote_ship(5, 0, 0);
    w.add_remote_ship(6, 0, 0);
    let st = RemoteState {
        x: 8000,
        y: 8000,
        ..Default::default()
    };
    let gun = RemoteWeapon {
        kind: RemoteWeaponKind::Bullet,
        level: 0,
        alternate: false,
        shrap: 0,
        shrap_level: 0,
        shrap_bouncing: false,
    };
    w.fire_remote(shooter, &st, 0, gun, &mut Vec::new());
    let other = w.ship_index(6).unwrap();
    w.fire_remote(other, &st, 0, gun, &mut Vec::new());
    assert_eq!(w.projectiles.len(), 2);
    w.remove_ship(5);
    assert!(w.projectiles.iter().all(|p| p.owner == 6));
    w.clear_weapons(6);
    assert!(w.projectiles.is_empty());
}

/// A thor's shrapnel seed takes the report's level however late the report is.
#[test]
fn a_late_thor_is_seeded_with_its_reported_level() {
    let seed = |late: u32| {
        let mut w = world(bare());
        let r = w.add_remote_ship(5, 0, 0);
        let st = RemoteState {
            x: 8000,
            y: 8000,
            x_speed: 1500,
            direction: 10,
            ..Default::default()
        };
        let thor = RemoteWeapon {
            kind: RemoteWeaponKind::Thor,
            level: 2,
            alternate: false,
            shrap: 3,
            shrap_level: 1,
            shrap_bouncing: false,
        };
        for _ in 0..late {
            w.step(&[]);
        }
        w.fire_remote(r, &st, late, thor, &mut Vec::new());
        w.projectiles[0].rng_seed
    };
    assert_eq!(seed(5), seed(0));
}

/// Your repel pushes from where your report puts you, where every other client
/// centres it.
#[test]
fn your_repel_is_where_your_report_says() {
    let mut w = world(bare());
    let me = w.add_ship(1, 0, 0);
    w.ships[me].pos = Pos::from_pixels(8000, 8000);
    w.ships[me].vel = Vel::from_wire(3000, 0);
    w.ships[me].items.repels = 1;
    let ev = w.step(&[ShipInput {
        repel: true,
        ..Default::default()
    }]);
    let at = ev
        .iter()
        .find_map(|e| match *e {
            Event::Repelled { pos, .. } => Some(pos.pixels()),
            _ => None,
        })
        .expect("repelled");
    let report = report_of(&w.ships[me]);
    assert_eq!((at.x, at.y), (report.x, report.y));
    assert_ne!(at.x, 8000, "the ship moved this tick");
}
