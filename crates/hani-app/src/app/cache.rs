// SPDX-License-Identifier: AGPL-3.0-only

//! What was made and is kept to be asked for again: the one cache type of the
//! application, with a bound (issue 460).
//!
//! Every picture, shape and model the application keeps so as not to make it
//! twice is in one of these. The bound is in bytes where entries differ in
//! size and a count where they do not, and what goes for it is what was asked
//! for longest ago.
//!
//! # Where one goes
//!
//! On `Hani` where whoever asks has it at hand: the pictures of the panels are
//! in `app/pictures.rs`. A cache that a thread, a future or a function with no
//! `Hani` asks is a `static` beside what fills it (`models`, `maps`,
//! `brush_pictures`), one of it, bounded as the others are. It locks itself, so
//! the same type is both.
//!
//! # What is on the screen stays
//!
//! A panel asks for its pictures at every view. With more of them in it than
//! the bound, the oldest is always the one asked for next, and every one would
//! be made again at every view. So a cache that is told where a view begins
//! ([`Cache::begin_view`]) does not let go what this view or the one before it
//! asked for, whatever the bound, and comes back within the bound once the
//! panel has closed. One that is never told has the plain bound.
//!
//! # Nothing is made under the lock
//!
//! [`Cache::get_or_make`] lets the lock go while it makes. Another thread is
//! not held up by a model of seconds, and a panic in what makes leaves the
//! cache as it was. Two that ask for the same thing at once may each make it:
//! the first to be done is kept, and both are given that one ([`Cache::keep`]).
//!
//! # The bounds of the large ones
//!
//! Those counted in hundreds of megabytes are in `app/cache/bounds.rs`, together,
//! smaller in a browser. [`Cache::let_go`] empties one of them for the memory and
//! says how much of it came free.

use std::collections::HashMap;
use std::convert::Infallible;
use std::hash::Hash;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use contracts::debug_ensures;

pub(super) mod bounds;

/// A bounded cache. See the module documentation.
pub(super) struct Cache<K, V> {
    kept: Mutex<Kept<K, V>>,
    /// The most that is kept, in what `weigh` counts.
    most: usize,
    weigh: fn(&V) -> usize,
}

struct Kept<K, V> {
    entries: HashMap<K, Entry<V>>,
    /// The weight of them all.
    weight: usize,
    /// How often one was asked for: each entry has the number of its last.
    asked: u64,
    /// The view under way, counted; `None` in a cache never told of one.
    view: Option<u64>,
    /// How many were ever put in: what a test counts to know that nothing was
    /// made twice.
    #[cfg(test)]
    made: usize,
}

struct Entry<V> {
    value: V,
    weight: usize,
    asked: u64,
    view: Option<u64>,
}

impl<K, V> Kept<K, V> {
    /// Whether the view under way, or the one before it, asked for `entry`.
    fn shows(&self, entry: &Entry<V>) -> bool {
        match (self.view, entry.view) {
            (Some(now), Some(asked)) => now - asked <= 1,
            _ => false,
        }
    }
}

impl<K: Clone + Eq + Hash, V> Kept<K, V> {
    /// Let go what was asked for longest ago until the rest is within `most`,
    /// or all that is left is on the screen.
    fn trim(&mut self, most: usize) {
        while self.weight > most {
            let oldest = (self.entries.iter())
                .filter(|(_, entry)| !self.shows(entry))
                .min_by_key(|(_, entry)| entry.asked)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { return };
            self.remove(&oldest);
        }
    }

    fn remove(&mut self, key: &K) {
        if let Some(entry) = self.entries.remove(key) {
            self.weight -= entry.weight;
        }
    }

    /// `entry` was asked for now.
    fn touch(&mut self, key: &K) -> Option<&V> {
        self.asked += 1;
        let entry = self.entries.get_mut(key)?;
        entry.asked = self.asked;
        entry.view = self.view;
        Some(&entry.value)
    }

    /// Keep `value`, of `weight`, under `key`, where nothing is, and trim to
    /// `most`.
    fn insert(&mut self, key: K, value: V, weight: usize, most: usize) {
        self.asked += 1;
        #[cfg(test)]
        {
            self.made += 1;
        }
        if weight > most && self.view.is_none() {
            return;
        }
        self.weight += weight;
        self.entries.insert(key, Entry { value, weight, asked: self.asked, view: self.view });
        self.trim(most);
    }
}

impl<K: Clone + Eq + Hash, V: Clone> Cache<K, V> {
    /// One that keeps `most` bytes, by what `weigh` says each comes to.
    pub(super) fn of_bytes(most: usize, weigh: fn(&V) -> usize) -> Self {
        let kept = Kept {
            entries: HashMap::new(),
            weight: 0,
            asked: 0,
            view: None,
            #[cfg(test)]
            made: 0,
        };
        Self { kept: Mutex::new(kept), most, weigh }
    }

    /// One that keeps `most` entries, each as big as the next.
    pub(super) fn of_count(most: usize) -> Self {
        Self::of_bytes(most, |_| 1)
    }

    /// A panic elsewhere with the lock held leaves whole entries: nothing in
    /// here runs what a caller gave, but for looking at one.
    fn kept(&self) -> MutexGuard<'_, Kept<K, V>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A view begins: what it asks for, and what the one before it asked for,
    /// is not let go. See the module documentation.
    pub(super) fn begin_view(&self) {
        let mut kept = self.kept();
        kept.view = Some(kept.view.map_or(0, |view| view + 1));
        kept.trim(self.most);
    }

    /// What is kept under `key`, which is asked for now.
    pub(super) fn get(&self, key: &K) -> Option<V> {
        self.get_if(key, |_| true)
    }

    /// What is kept under `key` if it `will_do`. One that will not is not
    /// asked for, and grows old.
    pub(super) fn get_if(&self, key: &K, will_do: impl FnOnce(&V) -> bool) -> Option<V> {
        let mut kept = self.kept();
        if !will_do(&kept.entries.get(key)?.value) {
            return None;
        }
        kept.touch(key).cloned()
    }

    /// Whether one that `will_do` is kept under `key`, which is not to ask for
    /// it.
    pub(super) fn holds_if(&self, key: &K, will_do: impl FnOnce(&V) -> bool) -> bool {
        self.kept().entries.get(key).is_some_and(|entry| will_do(&entry.value))
    }

    /// Keep `value` under `key`, in place of what was there, and let go what
    /// was asked for longest ago for it. One larger than the bound by itself
    /// is not kept, and nothing is let go for it, but in a cache that is told
    /// of views: there it stays while it is shown.
    #[debug_ensures(self.is_whole())]
    pub(super) fn put(&self, key: K, value: V) {
        let weight = (self.weigh)(&value);
        let mut kept = self.kept();
        kept.remove(&key);
        kept.insert(key, value, weight, self.most);
    }

    /// Keep `value` under `key` as [`Cache::put`] does, unless another came to
    /// be kept there first, and give the one that is: `value` or that. It is
    /// weighed before the lock is taken, and looked for and kept under one, so
    /// that no two who made the same thing are given two.
    #[debug_ensures(self.is_whole())]
    pub(super) fn keep(&self, key: K, value: V) -> V {
        let weight = (self.weigh)(&value);
        let mut kept = self.kept();
        if let Some(first) = kept.touch(&key) {
            return first.clone();
        }
        kept.insert(key, value.clone(), weight, self.most);
        value
    }

    /// What is kept under `key`, or what `make` makes, kept from now on. The
    /// lock is not held while it is made. See the module documentation.
    pub(super) fn try_get_or_make<E>(
        &self,
        key: &K,
        make: impl FnOnce() -> Result<V, E>,
    ) -> Result<V, E> {
        if let Some(value) = self.get(key) {
            return Ok(value);
        }
        make().map(|made| self.keep(key.clone(), made))
    }

    /// [`Cache::try_get_or_make`], of what can always be made.
    pub(super) fn get_or_make(&self, key: &K, make: impl FnOnce() -> V) -> V {
        let made: Result<V, Infallible> = self.try_get_or_make(key, || Ok(make()));
        match made {
            Ok(value) => value,
            Err(never) => match never {},
        }
    }

    /// Let `key` go.
    pub(super) fn remove(&self, key: &K) {
        self.kept().remove(key);
    }

    /// Let go every one whose key is not to `stay`.
    #[debug_ensures(self.is_whole())]
    pub(super) fn retain(&self, mut stay: impl FnMut(&K) -> bool) {
        let mut kept = self.kept();
        kept.entries.retain(|key, _| stay(key));
        kept.weight = kept.entries.values().map(|entry| entry.weight).sum();
    }

    /// Let everything go.
    pub(super) fn clear(&self) {
        drop(self.taken_out());
    }

    /// Everything that was kept, which is not any more.
    fn taken_out(&self) -> HashMap<K, Entry<V>> {
        let mut kept = self.kept();
        kept.weight = 0;
        std::mem::take(&mut kept.entries)
    }

    /// What holds between any two calls: the weight is that of what is kept,
    /// and within the bound but for what is on the screen.
    fn is_whole(&self) -> bool {
        let kept = self.kept();
        let weight: usize = kept.entries.values().map(|entry| entry.weight).sum();
        weight == kept.weight
            && (weight <= self.most || kept.entries.values().all(|entry| kept.shows(entry)))
    }

    /// The weight of what is kept.
    #[cfg(test)]
    pub(super) fn weight(&self) -> usize {
        self.kept().weight
    }

    /// What is kept, in no order.
    #[cfg(test)]
    pub(super) fn keys(&self) -> Vec<K> {
        self.kept().entries.keys().cloned().collect()
    }

    /// How many are kept.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.kept().entries.len()
    }

    /// The most that is kept.
    #[cfg(test)]
    pub(super) fn most(&self) -> usize {
        self.most
    }

    /// How many were ever put in, each one made.
    #[cfg(test)]
    pub(super) fn made(&self) -> usize {
        self.kept().made
    }
}

impl<K: Clone + Eq + Hash, T> Cache<K, Arc<T>> {
    /// Let everything go, for the memory, and say how many bytes came free: the
    /// `bytes` of each that nothing else holds. What the hand or a thread has
    /// still takes its memory, and is not counted.
    pub(super) fn let_go(&self, bytes: impl Fn(&T) -> usize) -> usize {
        let gone = self.taken_out().into_values();
        gone.filter_map(|entry| Arc::into_inner(entry.value)).map(|value| bytes(&value)).sum()
    }
}

#[cfg(test)]
mod tests;
