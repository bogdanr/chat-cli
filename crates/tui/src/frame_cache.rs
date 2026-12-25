//! A cache for things the draw path shows, bounded by an estimated size.

use std::{borrow::Borrow, collections::HashMap, hash::Hash};

/// Keeps what recent frames used and forgets the rest once the entries
/// together exceed the budget.
#[derive(Debug)]
pub struct FrameCache<K, V> {
    entries: HashMap<K, Entry<V>>,
    budget: usize,
    held: usize,
}

#[derive(Debug)]
struct Entry<V> {
    value: V,
    size: usize,
    last_frame: u64,
}

impl<K: Clone + Eq + Hash, V> FrameCache<K, V> {
    pub fn new(budget: usize) -> Self {
        Self {
            entries: HashMap::new(),
            budget,
            held: 0,
        }
    }

    /// Looks `key` up and notes that `frame` shows it.
    pub fn get<Q>(&mut self, key: &Q, frame: u64) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        let entry = self.entries.get_mut(key)?;
        entry.last_frame = frame;
        Some(&entry.value)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.entries.contains_key(key)
    }

    /// Adds an entry of about `size` bytes, then drops the entries unused for
    /// longest until the rest fit. What `frame` or the one before it showed
    /// always stays, even over budget: dropping it would only make the next
    /// frame build it again.
    pub fn insert(&mut self, key: K, value: V, size: usize, frame: u64) {
        let entry = Entry {
            value,
            size,
            last_frame: frame,
        };
        if let Some(replaced) = self.entries.insert(key, entry) {
            self.held -= replaced.size;
        }
        self.held += size;
        if self.held <= self.budget {
            return;
        }
        let mut unused: Vec<(u64, K)> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.last_frame.saturating_add(1) < frame)
            .map(|(key, entry)| (entry.last_frame, key.clone()))
            .collect();
        unused.sort_unstable_by_key(|(last_frame, _)| *last_frame);
        for (_, key) in unused {
            if self.held <= self.budget {
                break;
            }
            if let Some(dropped) = self.entries.remove(&key) {
                self.held -= dropped.size;
            }
        }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.held = 0;
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[cfg(test)]
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|(key, entry)| (key, &entry.value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_the_least_recently_shown_entries_over_budget() {
        let mut cache = FrameCache::new(30);
        cache.insert("a", 1, 10, 1);
        cache.insert("b", 2, 10, 2);
        cache.insert("c", 3, 10, 3);
        assert_eq!(cache.get("a", 9), Some(&1));

        cache.insert("d", 4, 10, 10);
        assert!(!cache.contains_key(&"b"), "shown longest ago");
        for key in ["a", "c", "d"] {
            assert!(cache.contains_key(&key), "{key} still fits");
        }
    }

    #[test]
    fn keeps_what_is_on_screen_even_over_budget() {
        let mut cache = FrameCache::new(15);
        for (index, key) in ["a", "b", "c"].into_iter().enumerate() {
            cache.insert(key, index, 10, 5);
        }
        assert_eq!(cache.len(), 3);

        cache.insert("d", 9, 10, 20);
        assert_eq!(cache.len(), 1, "a new screen replaces the old one");
    }

    #[test]
    fn replacing_an_entry_does_not_count_it_twice() {
        let mut cache = FrameCache::new(20);
        cache.insert("a", 1, 10, 1);
        for frame in 10..20 {
            cache.insert("b", 2, 10, frame);
        }
        assert!(cache.contains_key(&"a"));
    }
}
