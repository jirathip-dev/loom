use glam::DVec3;

pub type Room = [DVec3; 2];

const NOTHING: Room = [DVec3::INFINITY, DVec3::NEG_INFINITY];

#[derive(Clone, Debug, PartialEq)]
struct Branch {
    room: Room,
    own: Option<usize>,
    next: usize,
}

/// Boxes, each given by its lowest and its highest corner, in halves of halves, to find those near a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tree(Vec<Branch>);

pub fn both(one: Room, other: Room) -> Room {
    [one[0].min(other[0]), one[1].max(other[1])]
}

fn longest(of: DVec3) -> DVec3 {
    if of.x >= of.y && of.x >= of.z {
        DVec3::X
    } else if of.y >= of.z {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

impl Tree {
    pub fn new(rooms: &[Room]) -> Self {
        let mut tree = Self::default();
        let mut own: Vec<usize> = (0..rooms.len()).collect();
        if !own.is_empty() {
            tree.grow(rooms, &mut own);
        }
        tree
    }

    fn grow(&mut self, rooms: &[Room], own: &mut [usize]) {
        let each = own.iter().filter_map(|at| rooms.get(*at));
        let room = each.fold(NOTHING, |all, room| both(all, *room));
        let at = self.0.len();
        self.0.push(Branch {
            room,
            own: own.first().copied().filter(|_| own.len() == 1),
            next: 0,
        });
        if own.len() > 1 {
            let axis = longest(room[1] - room[0]);
            let middle = |at: &usize| {
                let room = rooms.get(*at);
                room.map_or(0.0, |[low, high]| (*low + *high).dot(axis))
            };
            own.sort_by(|a, b| middle(a).total_cmp(&middle(b)).then(a.cmp(b)));
            let (one, other) = own.split_at_mut(own.len() / 2);
            self.grow(rooms, one);
            self.grow(rooms, other);
        }
        let next = self.0.len();
        if let Some(branch) = self.0.get_mut(at) {
            branch.next = next;
        }
    }

    /// Takes the same boxes elsewhere, without putting them in another order.
    pub fn refit(&mut self, rooms: &[Room]) {
        for at in (0..self.0.len()).rev() {
            let room = |at: usize| self.0.get(at).map_or(NOTHING, |branch| branch.room);
            let after = self.0.get(at + 1).map_or(0, |branch| branch.next);
            let halves = both(room(at + 1), room(after));
            if let Some(branch) = self.0.get_mut(at) {
                let own = branch.own.and_then(|own| rooms.get(own));
                branch.room = own.copied().unwrap_or(halves);
            }
        }
    }

    /// The box that holds all of them.
    pub fn room(&self) -> Room {
        self.0.first().map_or(NOTHING, |branch| branch.room)
    }

    /// Hands over each box that `asks` says is of use, if all those round it are.
    pub fn seek(&self, mut asks: impl FnMut(Room) -> bool) -> impl Iterator<Item = usize> {
        let mut at = 0;
        std::iter::from_fn(move || {
            while let Some(branch) = self.0.get(at) {
                let meets = asks(branch.room);
                at = if meets { at + 1 } else { branch.next };
                if let Some(own) = branch.own.filter(|_| meets) {
                    return Some(own);
                }
            }
            None
        })
    }

    /// One whose box is near `at`, though another may be nearer: a guess to begin with.
    pub fn guess(&self, at: DVec3) -> Option<usize> {
        let far = |branch: &Branch| {
            let [low, high] = branch.room;
            at.distance_squared(at.clamp(low, high))
        };
        let mut own = 0;
        loop {
            let branch = self.0.get(own)?;
            if branch.own.is_some() {
                return branch.own;
            }
            let one = self.0.get(own + 1)?;
            let other = self.0.get(one.next);
            own = match other {
                Some(other) if far(other) < far(one) => one.next,
                _ => own + 1,
            };
        }
    }

    /// Those that share a place with the box from `low` to `high`.
    pub fn within(&self, low: DVec3, high: DVec3) -> impl Iterator<Item = usize> {
        self.seek(move |[from, to]| from.cmple(high).all() && to.cmpge(low).all())
    }
}
