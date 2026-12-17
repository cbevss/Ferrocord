//! Where you've been, for the back and forward arrows in the title bar.

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Place {
    pub guild: Option<String>,
    pub channel: Option<String>,
}

const LIMIT: usize = 50;

#[derive(Default)]
pub struct History {
    places: Vec<Place>,
    at: usize,
}

impl History {
    /// Call with wherever you are now. Does nothing if that's where you already
    /// were; otherwise it drops anything "forward" and remembers the new place.
    pub fn visit(&mut self, guild: Option<&str>, channel: Option<&str>) {
        if let Some(now) = self.places.get(self.at) {
            if now.guild.as_deref() == guild && now.channel.as_deref() == channel {
                return;
            }
            self.places.truncate(self.at + 1);
        }
        self.places.push(Place { guild: guild.map(str::to_owned), channel: channel.map(str::to_owned) });
        if self.places.len() > LIMIT {
            self.places.remove(0);
        }
        self.at = self.places.len() - 1;
    }

    pub fn can_back(&self) -> bool {
        self.at > 0
    }

    pub fn can_forward(&self) -> bool {
        self.at + 1 < self.places.len()
    }

    pub fn back(&mut self) -> Option<Place> {
        self.can_back().then(|| {
            self.at -= 1;
            self.places[self.at].clone()
        })
    }

    pub fn forward(&mut self) -> Option<Place> {
        self.can_forward().then(|| {
            self.at += 1;
            self.places[self.at].clone()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_and_forward() {
        let mut h = History::default();
        assert!(!h.can_back() && !h.can_forward());
        h.visit(None, None);
        h.visit(Some("g"), Some("a"));
        h.visit(Some("g"), Some("a"));
        h.visit(Some("g"), Some("b"));
        assert_eq!(h.back().unwrap().channel.as_deref(), Some("a"));
        // Being at the place we went back to isn't a new visit.
        h.visit(Some("g"), Some("a"));
        assert!(h.can_forward());
        assert_eq!(h.forward().unwrap().channel.as_deref(), Some("b"));
        h.back();
        h.visit(Some("g"), Some("c"));
        assert!(!h.can_forward());
        assert_eq!(h.back().unwrap().channel.as_deref(), Some("a"));
        assert_eq!(h.back().unwrap(), Place::default());
        assert!(h.back().is_none());
    }

    #[test]
    fn keeps_a_limited_number() {
        let mut h = History::default();
        for i in 0..200 {
            h.visit(None, Some(&i.to_string()));
        }
        let mut n = 0;
        while h.back().is_some() {
            n += 1;
        }
        assert_eq!(n, LIMIT - 1);
    }
}
