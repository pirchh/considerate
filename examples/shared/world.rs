//! A tiny deterministic 1-D survival world shared by the examples.
//!
//! The NPC lives on a line from 0 to 100. Food is at x = 30, water at
//! x = 70. Hunger, thirst and fatigue rise every tick. A wolf shows up for a
//! while in the middle of the run.

#![allow(dead_code)]

pub const FOOD_X: f32 = 30.0;
pub const WATER_X: f32 = 70.0;
const WOLF_ARRIVES: u32 = 24;
const WOLF_LEAVES: u32 = 36;

/// What the NPC perceives, normalized to [0, 1]. This is the reasoner's
/// context type.
#[derive(Debug, Clone, Copy)]
pub struct Senses {
    pub hunger: f32,
    pub thirst: f32,
    pub fatigue: f32,
    pub threat: f32,
    pub food_nearby: f32,
    pub water_nearby: f32,
}

#[derive(Debug, Clone)]
pub struct World {
    pub tick: u32,
    pub x: f32,
    pub hunger: f32,
    pub thirst: f32,
    pub fatigue: f32,
    pub wolf: Option<f32>,
    rng: u32,
}

impl World {
    pub fn new() -> Self {
        Self {
            tick: 0,
            x: 50.0,
            hunger: 0.35,
            thirst: 0.25,
            fatigue: 0.55,
            wolf: None,
            rng: 0x9E37_79B9,
        }
    }

    pub fn senses(&self) -> Senses {
        let near = |target: f32| 1.0 - ((self.x - target).abs() / 100.0).clamp(0.0, 1.0);
        Senses {
            hunger: self.hunger,
            thirst: self.thirst,
            fatigue: self.fatigue,
            threat: self
                .wolf
                .map_or(0.0, |w| 1.0 - ((w - self.x).abs() / 30.0).clamp(0.0, 1.0)),
            food_nearby: near(FOOD_X),
            water_nearby: near(WATER_X),
        }
    }

    /// Applies one second of the chosen action, then advances the world.
    pub fn step(&mut self, action: &str) {
        match action {
            "eat" => {
                if self.walk_to(FOOD_X) {
                    self.hunger -= 0.25;
                }
            }
            "drink" => {
                if self.walk_to(WATER_X) {
                    self.thirst -= 0.3;
                }
            }
            "sleep" => self.fatigue -= 0.12,
            "flee" => {
                if let Some(w) = self.wolf {
                    let away = if self.x >= w { 1.0 } else { -1.0 };
                    self.x = (self.x + away * 4.0).clamp(0.0, 100.0);
                }
            }
            _ => {
                // wander
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 17;
                self.rng ^= self.rng << 5;
                let dir = if self.rng.is_multiple_of(2) { 2.0 } else { -2.0 };
                self.x = (self.x + dir).clamp(0.0, 100.0);
            }
        }
        self.tick += 1;
        self.hunger = (self.hunger + 0.015).clamp(0.0, 1.0);
        self.thirst = (self.thirst + 0.02).clamp(0.0, 1.0);
        self.fatigue = (self.fatigue + if action == "sleep" { 0.0 } else { 0.015 }).clamp(0.0, 1.0);

        // Scripted wolf: appears near the NPC, chases at 2 m/s, then leaves.
        self.wolf = match (self.tick, self.wolf) {
            (WOLF_ARRIVES, _) => Some((self.x + 12.0).min(100.0)),
            (WOLF_LEAVES, _) => None,
            (_, Some(w)) => Some(w + (self.x - w).signum() * 2.0),
            (_, None) => None,
        };
    }

    /// Moves 5 m towards `target`; returns `true` if already there.
    fn walk_to(&mut self, target: f32) -> bool {
        let d = target - self.x;
        if d.abs() <= 1.0 {
            true
        } else {
            self.x += d.signum() * d.abs().min(5.0);
            false
        }
    }

    pub fn status_line(&self) -> String {
        let s = self.senses();
        format!(
            "t={:>3}  x={:>5.1}  hunger={:.2} thirst={:.2} fatigue={:.2} threat={:.2}",
            self.tick, self.x, s.hunger, s.thirst, s.fatigue, s.threat
        )
    }
}
