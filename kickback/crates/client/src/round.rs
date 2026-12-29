//! What the local player did in the running round: what it paid, the medals, and the moments worth telling at the end.

use bevy::prelude::*;

use crate::career::Medal;

/// How many of the best moments the summary tells.
pub const TOLD: usize = 3;

/// Something worth telling at the end of the round.
#[derive(Clone)]
pub struct Moment {
    /// Seconds into the round.
    pub at: f32,
    pub title: String,
    pub detail: String,
    pub worth: u32,
}

#[derive(Resource, Default)]
pub struct Round {
    pub xp: u32,
    pub kills: u32,
    pub deaths: u32,
    pub captures: u32,
    pub revives: u32,
    pub headshots: u32,
    pub pinned: u32,
    /// Kills on the FOBs of the own team.
    pub holds: u32,
    /// What paid: its name, how often, and the XP of all of them.
    pub paid: Vec<(String, u32, u32)>,
    pub medals: Vec<(Medal, u32)>,
    pub moments: Vec<Moment>,
    /// Looks opened in this round.
    pub opened: Vec<String>,
    /// Seconds since the round ended. The summary counts up along it.
    pub age: f32,
    /// The round has ended, and the summary was up.
    pub over: bool,
}

impl Round {
    pub fn pay(&mut self, label: &str, xp: u32) {
        self.xp += xp;
        match self.paid.iter_mut().find(|p| p.0 == label) {
            Some(p) => (p.1, p.2) = (p.1 + 1, p.2 + xp),
            None => self.paid.push((label.to_string(), 1, xp)),
        }
    }

    /// Counts a medal and returns how often it was earned in this round.
    pub fn medal(&mut self, medal: Medal) -> u32 {
        if let Some(m) = self.medals.iter_mut().find(|m| m.0 == medal) {
            m.1 += 1;
            return m.1;
        }
        self.medals.push((medal, 1));
        1
    }

    /// The best moments, in the order they happened. Two of the same kind say less than two different ones.
    pub fn best(&self) -> Vec<&Moment> {
        let mut list: Vec<&Moment> = self.moments.iter().collect();
        list.sort_by_key(|m| std::cmp::Reverse(m.worth));
        let mut told: Vec<&Moment> = Vec::new();
        for m in list {
            if told.len() < TOLD && told.iter().all(|t| t.title != m.title) {
                told.push(m);
            }
        }
        told.sort_by(|a, b| a.at.total_cmp(&b.at));
        told
    }

    /// What paid most, and the rest in one line.
    pub fn best_paid(&self, lines: usize) -> Vec<(String, u32, u32)> {
        let mut list = self.paid.clone();
        list.sort_by_key(|p| std::cmp::Reverse(p.2));
        if list.len() > lines {
            let rest = list.split_off(lines - 1);
            list.push(("OTHER".to_string(), rest.iter().map(|p| p.1).sum(), rest.iter().map(|p| p.2).sum()));
        }
        list
    }
}
