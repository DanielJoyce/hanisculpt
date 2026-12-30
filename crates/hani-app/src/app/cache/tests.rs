// SPDX-License-Identifier: AGPL-3.0-only

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Barrier;

use proptest::prelude::*;

use super::*;

/// One whose entries weigh what they are.
fn of_weights(most: usize) -> Cache<u8, usize> {
    Cache::of_bytes(most, |weight| *weight)
}

fn kept(cache: &Cache<u8, usize>) -> Vec<u8> {
    let mut keys: Vec<u8> = cache.kept().entries.keys().copied().collect();
    keys.sort_unstable();
    keys
}

#[test]
fn what_was_asked_for_longest_ago_goes() {
    let cache = Cache::of_count(3);
    for key in 0..3_u8 {
        cache.put(key, usize::from(key));
    }
    assert_eq!(cache.get(&0), Some(0));
    cache.put(3, 3);
    assert_eq!(kept(&cache), [0, 2, 3], "1 was asked for longest ago");
    // Looked at is not asked for, nor is one that will not do.
    assert!(cache.holds_if(&2, |_| true));
    assert_eq!(cache.get_if(&2, |_| false), None);
    cache.put(4, 4);
    assert_eq!(kept(&cache), [0, 3, 4]);
}

#[test]
fn the_bound_is_of_what_they_weigh() {
    let cache = of_weights(100);
    cache.put(0, 60);
    cache.put(1, 60);
    assert_eq!(kept(&cache), [1], "two of over half the bound");
    cache.put(1, 10);
    assert_eq!((cache.weight(), cache.len()), (10, 1), "in place of what was there");
    // One over the bound is given to who asked, and nothing goes for it.
    assert_eq!(cache.get_or_make(&2, || 101), 101);
    assert_eq!(kept(&cache), [1]);
    // Nor is what it was made again in place of left there to be taken for it.
    cache.put(1, 101);
    assert_eq!((kept(&cache), cache.weight()), (vec![], 0));
}

/// A panel with more in it than the bound makes each picture once, and the
/// bound holds again once it has closed.
#[test]
fn what_a_view_asks_for_stays_whatever_the_bound() {
    let cache = Cache::of_count(4);
    for _ in 0..5 {
        cache.begin_view();
        for key in 0..20_u8 {
            cache.get_or_make(&key, || key);
        }
    }
    assert_eq!((cache.made(), cache.len()), (20, 20));
    // The next view asks for one of them, and the one after that as well.
    cache.begin_view();
    cache.get(&7);
    assert_eq!(cache.len(), 20, "a view after is not yet a panel closed");
    cache.begin_view();
    assert_eq!(cache.len(), 4);
    assert_eq!(cache.get(&7), Some(7));
    // One larger than the whole bound is the same: made once while shown.
    let cache = of_weights(100);
    for _ in 0..3 {
        cache.begin_view();
        cache.get_or_make(&0, || 400);
    }
    assert_eq!(cache.made(), 1);
    cache.begin_view();
    cache.begin_view();
    assert_eq!(cache.weight(), 0);
}

/// Two threads that ask for the same thing while it is being made: neither
/// waits for the other, and both have the same one.
#[test]
fn two_that_ask_at_once_are_given_the_same_one() {
    let cache = Cache::of_count(4);
    let both_make = Barrier::new(2);
    let ask = || {
        cache.get_or_make(&0_u8, || {
            // Passed only with both in here: with the lock held while one is
            // made, the other never comes.
            both_make.wait();
            std::sync::Arc::new(7)
        })
    };
    let (one, other) = std::thread::scope(|scope| {
        let (one, other) = (scope.spawn(ask), scope.spawn(ask));
        (one.join().expect("made"), other.join().expect("made"))
    });
    assert!(std::sync::Arc::ptr_eq(&one, &other));
    assert_eq!((cache.made(), cache.len()), (1, 1));
}

/// Nor is there a moment between looking whether another made it first and
/// keeping it: each is weighed before that, and here waits there until the
/// other is weighed as well.
#[test]
fn two_made_at_once_are_one_however_they_fall() {
    static BOTH_WEIGH: Barrier = Barrier::new(2);
    let cache = Cache::of_bytes(100, |_: &Arc<u8>| {
        BOTH_WEIGH.wait();
        1
    });
    let ask = || cache.get_or_make(&0_u8, || Arc::new(7));
    let (one, other) = std::thread::scope(|scope| {
        let (one, other) = (scope.spawn(ask), scope.spawn(ask));
        (one.join().expect("made"), other.join().expect("made"))
    });
    assert!(Arc::ptr_eq(&one, &other), "two that asked at once were given two");
    assert_eq!((cache.made(), cache.len(), cache.weight()), (1, 1, 1));
}

/// What is let go for the memory is counted where it came free, by what it held
/// and not by what it was weighed at.
#[test]
fn what_another_holds_is_let_go_and_not_counted() {
    let cache = Cache::of_bytes(100, |_: &Arc<usize>| 10);
    let held = [3, 4, 5].map(|bytes| cache.get_or_make(&bytes, || Arc::new(bytes)));
    let three = held.into_iter().next().expect("three");
    assert_eq!(cache.let_go(|bytes| *bytes), 9);
    assert_eq!((*three, cache.len(), cache.weight()), (3, 0, 0));
    assert_eq!(cache.let_go(|bytes| *bytes), 0);
}

/// A panic in what makes, or in what looks, leaves the cache as it was and
/// open to the next who asks.
#[test]
fn a_panic_while_making_leaves_it_whole() {
    let cache = of_weights(100);
    cache.put(0, 60);
    let made = catch_unwind(AssertUnwindSafe(|| cache.get_or_make(&1, || panic!("a bad file"))));
    assert!(made.is_err());
    assert!(!cache.kept.is_poisoned(), "it was made under the lock");
    let looked = catch_unwind(AssertUnwindSafe(|| cache.get_if(&0, |_| panic!("a bad look"))));
    assert!(looked.is_err());
    assert_eq!(cache.get_or_make(&1, || 30), 30);
    assert_eq!((kept(&cache), cache.weight()), (vec![0, 1], 90));
    // And what could not be made is not kept as if it had been.
    assert_eq!(cache.try_get_or_make(&2, || Err("no")), Err("no"));
    assert_eq!(kept(&cache), [0, 1]);
}

#[derive(Debug, Clone)]
enum Step {
    Ask(u8),
    Put(u8, usize),
    Keep(u8, usize),
    Remove(u8),
    View,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0..12_u8).prop_map(Step::Ask),
        4 => (0..12_u8, 0..60_usize).prop_map(|(key, weight)| Step::Put(key, weight)),
        2 => (0..12_u8, 0..60_usize).prop_map(|(key, weight)| Step::Keep(key, weight)),
        1 => (0..12_u8).prop_map(Step::Remove),
        1 => Just(Step::View),
    ]
}

proptest! {
    /// Against the plainest thing that does the same: a list, the one asked
    /// for last at its end, each with the view that asked.
    #[test]
    fn it_keeps_what_a_plain_list_would(steps in proptest::collection::vec(step(), 1..60)) {
        const MOST: usize = 100;
        let cache = of_weights(MOST);
        let mut list: Vec<(u8, usize, Option<u32>)> = Vec::new();
        let mut view: Option<u32> = None;
        for step in steps {
            match step {
                Step::Ask(key) => {
                    let at = list.iter().position(|(held, ..)| *held == key);
                    let held = at.map(|at| list.remove(at).1);
                    list.extend(held.map(|weight| (key, weight, view)));
                    prop_assert_eq!(cache.get(&key), held);
                }
                Step::Put(key, weight) => {
                    list.retain(|(held, ..)| *held != key);
                    list.push((key, weight, view));
                    cache.put(key, weight);
                }
                Step::Keep(key, weight) => {
                    let at = list.iter().position(|(held, ..)| *held == key);
                    let first = at.map_or(weight, |at| list.remove(at).1);
                    list.push((key, first, view));
                    prop_assert_eq!(cache.keep(key, weight), first);
                }
                Step::Remove(key) => {
                    list.retain(|(held, ..)| *held != key);
                    cache.remove(&key);
                }
                Step::View => {
                    view = Some(view.map_or(0, |view| view + 1));
                    cache.begin_view();
                }
            }
            while list.iter().map(|(_, weight, _)| weight).sum::<usize>() > MOST {
                let shown = |asked: Option<u32>| {
                    asked.zip(view).is_some_and(|(asked, view)| asked + 1 >= view)
                };
                let Some(at) = list.iter().position(|(.., asked)| !shown(*asked)) else { break };
                list.remove(at);
            }
            let mut keys: Vec<u8> = list.iter().map(|(key, ..)| *key).collect();
            keys.sort_unstable();
            prop_assert_eq!(kept(&cache), keys);
            prop_assert!(cache.is_whole());
        }
    }
}
