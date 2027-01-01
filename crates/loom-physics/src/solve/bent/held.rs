use super::super::link::skew;
use super::{Bent, Both, Leash, Part, Place, STILL, even};
use crate::soft::{Bound, Grip};
use glam::{DMat3, DVec3};
use std::collections::BTreeSet;

/// A bendy thing as another one that is near it pushes it: by points on it that change in each part of a step.
pub trait Bends {
    fn tie(&mut self, struck: bool);
    fn lean(&mut self, places: &BTreeSet<usize>) -> bool;
    fn held_by(&self, on: &Bound) -> [Part; 2];
    fn at(&self, parts: &[Part; 2]) -> DVec3;
    fn loose_at(&self, parts: &[Part; 2]) -> DVec3;
    fn leap(&mut self);
    fn back(&mut self);
    fn arm(&self, parts: &mut [Part; 2], roll: DVec3);
    fn posed(&self, parts: &[Part; 2]) -> Option<DVec3>;
    fn leashes(&self) -> Vec<Leash>;
    fn answer(&self, parts: &[Part; 2]) -> (Vec<Both<DMat3>>, DMat3);
    fn speeds(&self) -> Vec<Both<DVec3>>;
    fn go_as(&mut self, speeds: &[Both<DVec3>]);
    fn grip(&self, parts: &[Part; 2], roll: DVec3) -> Grip;
}

fn blend(places: &[Place], parts: &[Part; 2]) -> DVec3 {
    let each = parts.iter().filter_map(|part| {
        let own = places.get(part.place)?;
        Some(own.at * part.share + own.turn * part.off)
    });
    each.sum()
}

impl Bends for Bent<'_> {
    fn tie(&mut self, struck: bool) {
        self.tied = true;
        self.struck |= struck;
    }

    fn lean(&mut self, places: &BTreeSet<usize>) -> bool {
        self.leans = true;
        self.fixed.resize(self.places.len(), false);
        self.stopped.resize(self.places.len(), false);
        let goals = self.goals.iter().map(|goal| goal.at(self.passed));
        let each = self.places.iter_mut().zip(goals);
        let each = each.zip(&self.stopped).zip(&mut self.fixed).enumerate();
        let mut anew = false;
        for (at, (((own, goal), stopped), fixed)) in each {
            if (*stopped || places.contains(&at)) && !*fixed {
                own.speed.turns = goal.speed.turns;
                (*fixed, anew) = (true, true);
            }
        }
        if anew {
            self.link_up();
        }
        anew
    }

    fn held_by(&self, on: &Bound) -> [Part; 2] {
        self.parts(on)
    }

    fn at(&self, parts: &[Part; 2]) -> DVec3 {
        blend(&self.places, parts)
    }

    fn loose_at(&self, parts: &[Part; 2]) -> DVec3 {
        blend(&self.loose, parts)
    }

    fn leap(&mut self) {
        self.before = Some((self.places.clone(), self.passed));
        self.onward(self.stride);
    }

    fn back(&mut self) {
        if let Some((places, passed)) = self.before.take() {
            (self.places, self.passed) = (places, passed);
        }
    }

    fn arm(&self, parts: &mut [Part; 2], roll: DVec3) {
        for part in parts {
            part.arm = part.arm_of(&self.places, roll);
        }
    }

    fn posed(&self, parts: &[Part; 2]) -> Option<DVec3> {
        self.soft.led.as_ref()?;
        let each = parts.iter().filter_map(|part| {
            let goal = self.goals.get(part.place)?.at(self.passed);
            let arm = goal.turn * part.off;
            Some(goal.speed.goes * part.share + goal.speed.turns.cross(arm))
        });
        Some(each.sum())
    }

    fn leashes(&self) -> Vec<Leash> {
        self.leashed()
    }

    fn answer(&self, parts: &[Part; 2]) -> (Vec<Both<DMat3>>, DMat3) {
        let mut gives = vec![STILL; self.places.len()];
        for part in parts {
            let held = self.held.get(part.place).copied().unwrap_or(true);
            if let Some(own) = gives.get_mut(part.place).filter(|_| !held) {
                own.goes += even(part.share);
                own.turns += skew(part.arm);
            }
        }
        self.chain.solve(&mut gives, STILL);
        let own = parts.iter().map(|part| {
            let gives = gives.get(part.place).copied().unwrap_or(STILL);
            gives.goes * part.share - skew(part.arm) * gives.turns
        });
        let own = own.fold(DMat3::ZERO, |sum, own| sum + own);
        (gives, own)
    }

    fn speeds(&self) -> Vec<Both<DVec3>> {
        self.places.iter().map(|own| own.speed).collect()
    }

    fn go_as(&mut self, speeds: &[Both<DVec3>]) {
        for (own, speed) in self.places.iter_mut().zip(speeds) {
            own.speed = *speed;
        }
    }

    fn grip(&self, parts: &[Part; 2], roll: DVec3) -> Grip {
        let on = self.soft.row().map_or_else(Default::default, |row| {
            row.borne(parts.map(|part| (part.place, short(part.share), part.off.as_vec3())))
        });
        Grip {
            on,
            roll: roll.as_vec3(),
        }
    }
}

fn short(of: f64) -> f32 {
    DVec3::splat(of).as_vec3().x
}
