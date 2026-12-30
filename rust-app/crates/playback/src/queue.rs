//! Queue core logic, ported from the Kotlin original.
//!
//! Sources: `shared/src/commonMain/kotlin/com/metrolist/shared/playback/MusicQueue.kt`,
//! `QueueSource.kt`, `QueueEnqueue.kt` and `SpreadShuffle.kt` in the same package,
//! plus the repeat-mode handling in `deviceconnect/DeviceConnectPlaybackReducer.kt`,
//! `deviceconnect/DeviceConnectRemote.kt` and `ui/components/PlayerArtworkPrefetch.kt`.
//!
//! The Kotlin `MusicQueue` stores full `SongItem` models and publishes them
//! through `StateFlow`s. This port keeps the order core only: `QueueEntry` reduces
//! `MusicQueueEntry(key, song)` to the entry key plus song id and title, because
//! the playback crate does not depend on the full song model yet. Consequently the
//! queue-source partitionings of the original (recommendations, manually queued
//! songs, promoted suggestions) and the filtering of unavailable songs are not
//! modeled; every entry is treated as playable and explicitly queued.
//!
//! Repeat modes live at the player level in the Kotlin original, not in
//! `MusicQueue`. The ported behavior follows the player sources: a manual skip
//! wraps around only with `RepeatMode::All`, while `RepeatMode::One` replays the
//! current song on natural track end in `advance_naturally`, exactly like
//! `DeviceConnectRemote.advanceNaturally`.

use metrolist_core::RepeatMode;

/// Share of the average gap that a song of a group may move, from `SpreadShuffle.kt`.
const GAP_JITTER: f64 = 0.4;

/// How far ahead `SpreadShuffle.kt` looks for a song to swap with.
const SWAP_DISTANCE: usize = 16;

/// One queue entry, mirroring `MusicQueueEntry(key, song)` with the song
/// reduced to its id and title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueEntry {
    /// Stable occurrence key, assigned by the queue like `nextEntryKey` in Kotlin.
    pub key: i64,
    /// Identifier of the song, mirroring `SongItem.id`.
    pub song_id: String,
    /// Display title of the song, mirroring `SongItem.title`.
    pub title: String,
}

/// Immutable copy of the queue for `snapshot` and `restore`, mirroring the
/// stored fields of `MusicQueueSnapshot`. The current position is stored as the
/// entry key, which is more robust than the Kotlin index because keys survive
/// reorders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueSnapshot {
    /// Entries in displayed (possibly shuffled) order.
    pub displayed: Vec<QueueEntry>,
    /// Entries in original order.
    pub original: Vec<QueueEntry>,
    /// Key of the current entry, `None` when nothing is selected.
    pub current_key: Option<i64>,
    /// Whether the displayed order is shuffled.
    pub shuffled: bool,
}

/// The playback queue.
///
/// Keeps the entries in original order and in displayed order (which differs
/// while shuffling) plus the current position, mirroring the `originalEntries`,
/// `displayedEntries` and `currentIndex` of the Kotlin `MusicQueue`. Both lists
/// always hold the same entries, identified by their key.
#[derive(Debug, Default)]
pub struct MusicQueue {
    original: Vec<QueueEntry>,
    displayed: Vec<QueueEntry>,
    current: Option<usize>,
    repeat_mode: RepeatMode,
    shuffled: bool,
    next_key: i64,
}

impl MusicQueue {
    /// Creates an empty queue with no current entry and `RepeatMode::Off`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of entries in the queue.
    pub fn len(&self) -> usize {
        self.displayed.len()
    }

    /// Whether the queue has no entries.
    pub fn is_empty(&self) -> bool {
        self.displayed.is_empty()
    }

    /// Entries in displayed order, which is the shuffled order while shuffling.
    pub fn displayed_entries(&self) -> &[QueueEntry] {
        &self.displayed
    }

    /// Entries in original order.
    pub fn original_entries(&self) -> &[QueueEntry] {
        &self.original
    }

    /// Index of the current entry in the displayed order. Mirrors
    /// `MusicQueue.currentIndex` with the Kotlin sentinel `-1` mapped to `None`.
    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    /// The current entry, `None` when the queue is empty or nothing is selected.
    pub fn current(&self) -> Option<&QueueEntry> {
        self.current.and_then(|index| self.displayed.get(index))
    }

    /// Key of the current entry.
    pub fn current_key(&self) -> Option<i64> {
        self.current().map(|entry| entry.key)
    }

    /// The configured repeat mode.
    pub fn repeat_mode(&self) -> RepeatMode {
        self.repeat_mode
    }

    /// Sets the repeat mode. The Kotlin original keeps this state at the player
    /// level outside `MusicQueue`; the queue only reads it for skip decisions.
    pub fn set_repeat_mode(&mut self, repeat_mode: RepeatMode) {
        self.repeat_mode = repeat_mode;
    }

    /// Whether the displayed order is currently shuffled.
    pub fn is_shuffled(&self) -> bool {
        self.shuffled
    }

    /// Appends a song at the end of the queue, mirroring `addToQueue` with the
    /// default insert index, the "add last" enqueue kind of `QueueEnqueue.kt`.
    ///
    /// With `prevent_duplicates`, other occurrences of the same song id are
    /// removed first (the current entry is kept, like `removeSongs` with
    /// `keepCurrent = true`) and the song is not added when it already is the
    /// current one. Returns the key of the new entry, or `None` when the song
    /// was skipped as a duplicate of the current entry. Nothing is selected
    /// automatically, like in Kotlin.
    pub fn add_last(
        &mut self,
        song_id: &str,
        title: &str,
        prevent_duplicates: bool,
    ) -> Option<i64> {
        if prevent_duplicates {
            self.remove_song_ids(song_id);
            if self.current().map(|entry| entry.song_id.as_str()) == Some(song_id) {
                return None;
            }
        }
        let entry = self.make_entry(song_id, title);
        let key = entry.key;
        self.displayed.push(entry.clone());
        self.original.push(entry);
        Some(key)
    }

    /// Inserts a song right behind the current entry, mirroring `playNext`, the
    /// "play next" enqueue kind of `QueueEnqueue.kt`. With no current entry the
    /// song is inserted at the front, like the Kotlin
    /// `(currentIndex + 1).coerceIn(0, size)` with index `-1`.
    ///
    /// Duplicate handling matches `add_last`. Returns the key of the new entry
    /// or `None` when the song was skipped as a duplicate of the current entry.
    pub fn add_next(
        &mut self,
        song_id: &str,
        title: &str,
        prevent_duplicates: bool,
    ) -> Option<i64> {
        if prevent_duplicates {
            self.remove_song_ids(song_id);
            if self.current().map(|entry| entry.song_id.as_str()) == Some(song_id) {
                return None;
            }
        }
        let entry = self.make_entry(song_id, title);
        let key = entry.key;
        let insert_at = self
            .current
            .map(|index| index + 1)
            .unwrap_or(0)
            .min(self.displayed.len());
        let original_insert_at = if self.shuffled {
            self.current_key()
                .and_then(|current_key| {
                    self.original
                        .iter()
                        .position(|entry| entry.key == current_key)
                })
                .map(|index| index + 1)
                .unwrap_or(0)
        } else {
            insert_at
        };
        self.displayed.insert(insert_at, entry.clone());
        self.original.insert(original_insert_at, entry);
        Some(key)
    }

    /// Removes the entry with the given key, mirroring `removeAt` with the
    /// default `advanceCurrentToSuccessor = false`.
    ///
    /// When the current entry is removed, the successor slides into its place
    /// and becomes current; when the removed entry was the last one, the new
    /// last entry becomes current, and when the queue becomes empty nothing is
    /// current. Returns whether an entry was removed.
    pub fn remove(&mut self, key: i64) -> bool {
        let Some(index) = self.displayed_position(key) else {
            return false;
        };
        self.displayed.remove(index);
        self.original.retain(|entry| entry.key != key);
        self.current = match self.current {
            Some(current) if !self.displayed.is_empty() => {
                Some((current - usize::from(index < current)).min(self.displayed.len() - 1))
            }
            _ => None,
        };
        true
    }

    /// Moves the entry with the given key to `new_index` in the displayed order,
    /// mirroring `move(from, to)`. The current entry follows its song. While not
    /// shuffled the original order becomes the displayed order, like in Kotlin;
    /// while shuffled the original order is left unchanged, because the Kotlin
    /// original only repositions promoted suggestions and play-next songs there,
    /// which this port does not model. Returns `false` when the key is unknown,
    /// the index is out of bounds, or the entry would not change place.
    ///
    /// The method is named `r#move` because `move` is a Rust keyword.
    pub fn r#move(&mut self, key: i64, new_index: usize) -> bool {
        let Some(from) = self.displayed_position(key) else {
            return false;
        };
        if new_index >= self.displayed.len() || from == new_index {
            return false;
        }
        let current_key = self.current_key();
        let entry = self.displayed.remove(from);
        self.displayed.insert(new_index, entry);
        self.current = current_key.and_then(|key| self.displayed_position(key));
        if !self.shuffled {
            self.original = self.displayed.clone();
        }
        true
    }

    /// Removes all entries and deselects the current entry.
    ///
    /// The Kotlin original has no `clear`; this mirrors `setQueue` with an empty
    /// list, which also resets the shuffle flag but keeps the repeat mode (player
    /// state in Kotlin) and keeps counting entry keys.
    pub fn clear(&mut self) {
        self.displayed.clear();
        self.original.clear();
        self.current = None;
        self.shuffled = false;
    }

    /// Selects the entry at `index` in the displayed order, mirroring `skipTo`.
    /// Returns `None` and changes nothing when the index is out of bounds, like
    /// the Kotlin `getOrNull`.
    pub fn skip_to(&mut self, index: usize) -> Option<QueueEntry> {
        let entry = self.displayed.get(index)?.clone();
        self.current = Some(index);
        Some(entry)
    }

    /// The entry that would play next without changing the selection, mirroring
    /// `peekNext`. Like the Kotlin original, this does not apply repeat modes;
    /// with no current entry it returns the first entry.
    pub fn peek_next(&self) -> Option<&QueueEntry> {
        self.displayed
            .get(self.current.map(|index| index + 1).unwrap_or(0))
    }

    /// Advances to the next entry, mirroring `getNext()` combined with the
    /// player-level repeat handling (action `NEXT` in
    /// `DeviceConnectPlaybackReducer.kt` and `PlayerArtworkPrefetch.kt`).
    ///
    /// With no current entry the first entry is selected, like the Kotlin
    /// `skipTo(currentIndex + 1)` with index `-1`. At the last entry the queue
    /// wraps to the first entry only with `RepeatMode::All`; with `Off` and
    /// `One` it returns `None` and keeps the selection, because the Kotlin
    /// original applies `RepeatMode::One` only to natural track end (see
    /// `advance_naturally`). Returns the newly current entry.
    pub fn skip_next(&mut self) -> Option<QueueEntry> {
        if self.displayed.is_empty() {
            return None;
        }
        let next = match self.current {
            Some(index) if index + 1 < self.displayed.len() => index + 1,
            Some(_) if self.repeat_mode == RepeatMode::All => 0,
            Some(_) => return None,
            None => 0,
        };
        self.current = Some(next);
        self.displayed.get(next).cloned()
    }

    /// Goes back to the previous entry, mirroring `getPrevious()` combined with
    /// the player-level repeat handling (action `PREVIOUS` in
    /// `DeviceConnectPlaybackReducer.kt`).
    ///
    /// At the first entry the queue wraps to the last entry only with
    /// `RepeatMode::All`; with `Off` and `One` it returns `None` and keeps the
    /// selection, like `MusicQueue.getPrevious()`, whose `skipTo(index - 1)`
    /// finds nothing at index `-1`. With no current entry it returns `None`,
    /// like both Kotlin sources. Returns the newly current entry.
    pub fn skip_previous(&mut self) -> Option<QueueEntry> {
        let index = self.current?;
        let previous = if index > 0 {
            index - 1
        } else if self.repeat_mode == RepeatMode::All && !self.displayed.is_empty() {
            self.displayed.len() - 1
        } else {
            return None;
        };
        self.current = Some(previous);
        self.displayed.get(previous).cloned()
    }

    /// Handles a natural track end, mirroring `DeviceConnectRemote.advanceNaturally`.
    ///
    /// With `RepeatMode::One` the current entry is returned again (the Kotlin
    /// original selects the current index instead of going next); with `Off`
    /// and `All` it behaves like `skip_next`, so `All` wraps to the first entry
    /// and `Off` returns `None` at the last entry. Returns the entry that should
    /// play next.
    pub fn advance_naturally(&mut self) -> Option<QueueEntry> {
        if self.repeat_mode == RepeatMode::One {
            return self.current().cloned();
        }
        self.skip_next()
    }

    /// Turns shuffling on and reorders the upcoming entries with a deterministic
    /// seeded shuffle, mirroring `toggleShuffle(preserveHistory = true)` with a
    /// fixed seed instead of `Random.Default`.
    ///
    /// Entries up to and including the current one keep their places (the played
    /// history is preserved, like in Kotlin); the remaining entries are taken in
    /// original order and spread-shuffled with the ported `SpreadShuffle.kt` gap
    /// logic, which keeps copies of the same song id apart and away from the
    /// current song at the start. The artist and album groupings of the original
    /// collapse to the song id because `QueueEntry` carries neither. Calling
    /// `shuffle` again with the same seed reproduces the same order; calling it
    /// while already shuffled re-shuffles instead of toggling off, which is a
    /// deliberate deviation (use `unshuffle` for that). Does nothing on an empty
    /// queue, like `toggleShuffle`.
    pub fn shuffle(&mut self, seed: u64) {
        if self.displayed.is_empty() {
            return;
        }
        let prefix_len = self.current.map(|index| index + 1).unwrap_or(0);
        let prefix: Vec<QueueEntry> = self.displayed[..prefix_len].to_vec();
        let prefix_keys: std::collections::HashSet<i64> =
            prefix.iter().map(|entry| entry.key).collect();
        let remaining: Vec<QueueEntry> = self
            .original
            .iter()
            .filter(|entry| !prefix_keys.contains(&entry.key))
            .cloned()
            .collect();
        let mut rng = SplitMix64::new(seed);
        let mut shuffled_rest = spread_shuffled(&remaining, prefix.last(), &mut rng);
        let mut displayed = prefix;
        displayed.append(&mut shuffled_rest);
        self.displayed = displayed;
        self.shuffled = true;
        self.current = if prefix_len > 0 {
            Some(prefix_len - 1)
        } else {
            None
        };
    }

    /// Turns shuffling off, mirroring `toggleShuffle(preserveHistory = true)`
    /// when it disables shuffle: the played prefix up to the current entry keeps
    /// its place and the remaining entries return in original order, which then
    /// becomes the original order again, like in Kotlin. Does nothing when the
    /// queue is not shuffled (the Kotlin toggle would turn shuffle on instead;
    /// use `shuffle` for that).
    pub fn unshuffle(&mut self) {
        if !self.shuffled {
            return;
        }
        let prefix_len = self.current.map(|index| index + 1).unwrap_or(0);
        let prefix_keys: std::collections::HashSet<i64> = self.displayed[..prefix_len]
            .iter()
            .map(|entry| entry.key)
            .collect();
        let mut displayed: Vec<QueueEntry> = self.displayed[..prefix_len].to_vec();
        displayed.extend(
            self.original
                .iter()
                .filter(|entry| !prefix_keys.contains(&entry.key))
                .cloned(),
        );
        self.original = displayed.clone();
        self.displayed = displayed;
        self.shuffled = false;
        self.current = if prefix_len > 0 {
            Some(prefix_len - 1)
        } else {
            None
        };
    }

    /// Returns a snapshot of the queue, mirroring the stored fields of
    /// `MusicQueueSnapshot`. The current position is stored as the entry key
    /// rather than an index, which survives reorders. The repeat mode is player
    /// state and deliberately not part of the snapshot, like in Kotlin.
    pub fn snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            displayed: self.displayed.clone(),
            original: self.original.clone(),
            current_key: self.current_key(),
            shuffled: self.shuffled,
        }
    }

    /// Restores a snapshot produced by `snapshot`. Entries keep their keys and
    /// the key counter stays above every restored key, like the Kotlin
    /// `nextEntryKey = maxOf(nextEntryKey, key + 1)`. The current entry is
    /// re-located by key; when the key is gone, nothing is current. The shuffle
    /// flag is only restored for a non-empty queue, like `forRestore`. Unlike
    /// the Kotlin original, the snapshot is trusted to be structurally valid
    /// instead of being normalized through `forRestore`.
    pub fn restore(&mut self, snapshot: &QueueSnapshot) {
        self.displayed = snapshot.displayed.clone();
        self.original = snapshot.original.clone();
        self.shuffled = snapshot.shuffled && !self.displayed.is_empty();
        self.current = snapshot
            .current_key
            .and_then(|key| self.displayed_position(key));
        if let Some(max_key) = self
            .displayed
            .iter()
            .chain(self.original.iter())
            .map(|entry| entry.key)
            .max()
        {
            self.next_key = self.next_key.max(max_key + 1);
        }
    }

    /// Creates an entry with the next free key, like the Kotlin `nextEntryKey`.
    fn make_entry(&mut self, song_id: &str, title: &str) -> QueueEntry {
        let entry = QueueEntry {
            key: self.next_key,
            song_id: song_id.to_string(),
            title: title.to_string(),
        };
        self.next_key += 1;
        entry
    }

    /// Position of the entry with the given key in the displayed order.
    fn displayed_position(&self, key: i64) -> Option<usize> {
        self.displayed.iter().position(|entry| entry.key == key)
    }

    /// Removes every entry with the given song id except the current one,
    /// mirroring `removeSongs(songIds, keepCurrent = true)`, and re-locates the
    /// current entry afterwards.
    fn remove_song_ids(&mut self, song_id: &str) {
        let current_key = self.current_key();
        self.displayed
            .retain(|entry| entry.song_id != song_id || Some(entry.key) == current_key);
        self.original
            .retain(|entry| entry.song_id != song_id || Some(entry.key) == current_key);
        self.current = current_key.and_then(|key| self.displayed_position(key));
    }
}

/// Deterministic PRNG (SplitMix64) so that shuffles are reproducible from a
/// seed. The Kotlin original uses `kotlin.random.Random`, whose stream this
/// does not reproduce; the algorithm structure is ported, the stream is not.
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform double in `[0, 1)` with 53-bit precision, like `Random.nextDouble`.
    fn next_f64(&mut self) -> f64 {
        const SCALE: f64 = 1.0 / ((1u64 << 53) as f64);
        ((self.next_u64() >> 11) as f64) * SCALE
    }

    /// Uniform index in `0..bound` via multiply-high, like `Random.nextInt(bound)`.
    fn next_below(&mut self, bound: usize) -> usize {
        debug_assert!(bound > 0);
        ((u128::from(self.next_u64()) * bound as u128) >> 64) as usize
    }
}

/// Fisher-Yates shuffle, mirroring the Kotlin `List.shuffled(random)`.
fn shuffled_indices(items: &[usize], rng: &mut SplitMix64) -> Vec<usize> {
    let mut result = items.to_vec();
    for i in (1..result.len()).rev() {
        let j = rng.next_below(i + 1);
        result.swap(i, j);
    }
    result
}

/// Port of the `spread` function of `SpreadShuffle.kt`: gives each group of
/// equal song ids evenly spaced places on a circle, from a random start and
/// with jitter. The original groups by artist, album and song id; because
/// `QueueEntry` carries neither artist nor album, all three groupings collapse
/// to the song id, and level 3 falls back to a plain shuffle as in the original.
fn spread(items: &[usize], keys: &[&str], level: usize, rng: &mut SplitMix64) -> Vec<usize> {
    if level >= 3 {
        return shuffled_indices(items, rng);
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for &item in items {
        match groups.iter_mut().find(|group| keys[group[0]] == keys[item]) {
            Some(group) => group.push(item),
            None => groups.push(vec![item]),
        }
    }
    if groups.len() == 1 {
        return spread(items, keys, level + 1, rng);
    }
    let mut positioned: Vec<(usize, f64)> = Vec::new();
    for group in &groups {
        let ordered = if group.len() == 1 {
            group.clone()
        } else {
            spread(group, keys, level + 1, rng)
        };
        let start = rng.next_f64();
        let group_len = group.len() as f64;
        for (index, &item) in ordered.iter().enumerate() {
            let place = ((index as f64 + start + GAP_JITTER * rng.next_f64()) / group_len) % 1.0;
            positioned.push((item, place));
        }
    }
    positioned.sort_by(|a, b| a.1.total_cmp(&b.1));
    positioned.into_iter().map(|(item, _)| item).collect()
}

/// Port of the `separateNeighbours` function of `SpreadShuffle.kt`, reduced to
/// song ids: adjacent copies of the same song are swapped with a later
/// different song, looking up to `SWAP_DISTANCE` places ahead first. The artist
/// and album clash rules of the original are omitted (see `spread`).
fn separate_neighbours(order: &mut [usize], keys: &[&str], before: Option<&str>) {
    let mut previous = before;
    for index in 0..order.len() {
        let current = keys[order[index]];
        if let Some(last) = previous {
            if last == current {
                let last_index = order.len() - 1;
                let nearby_end = (index + SWAP_DISTANCE).min(last_index);
                let mut swap = None;
                for candidate in (index + 1)..=nearby_end {
                    if keys[order[candidate]] != last {
                        swap = Some(candidate);
                        break;
                    }
                }
                if swap.is_none() {
                    for candidate in (index + 1)..order.len() {
                        if keys[order[candidate]] != last {
                            swap = Some(candidate);
                            break;
                        }
                    }
                }
                match swap {
                    Some(candidate) => order.swap(index, candidate),
                    None => return,
                }
            }
        }
        previous = Some(keys[order[index]]);
    }
}

/// Port of `spreadShuffled(after) { it.song }` from `SpreadShuffle.kt`: shuffles
/// the entries while keeping copies of the same song id apart, and keeps them
/// away from the start when `after` plays right before the result.
fn spread_shuffled(
    entries: &[QueueEntry],
    after: Option<&QueueEntry>,
    rng: &mut SplitMix64,
) -> Vec<QueueEntry> {
    if entries.len() < 2 {
        return entries.to_vec();
    }
    let mut keys: Vec<&str> = entries.iter().map(|entry| entry.song_id.as_str()).collect();
    if let Some(after) = after {
        keys.push(after.song_id.as_str());
    }
    let sentinel = entries.len();
    let indices: Vec<usize> = (0..keys.len()).collect();
    let spread_order = spread(&indices, &keys, 0, rng);
    let start = if after.is_some() {
        spread_order
            .iter()
            .position(|&index| index == sentinel)
            .map(|position| position + 1)
            .unwrap_or(0)
    } else {
        0
    };
    let mut order: Vec<usize> = spread_order[start..]
        .iter()
        .chain(spread_order[..start].iter())
        .copied()
        .filter(|&index| index < sentinel)
        .collect();
    separate_neighbours(&mut order, &keys, after.map(|entry| entry.song_id.as_str()));
    order
        .into_iter()
        .map(|index| entries[index].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a queue with the given song ids, all added last, nothing current.
    fn queue_with(song_ids: &[&str]) -> MusicQueue {
        let mut queue = MusicQueue::new();
        for song_id in song_ids {
            queue.add_last(song_id, &format!("Song {song_id}"), false);
        }
        queue
    }

    fn displayed_ids(queue: &MusicQueue) -> Vec<&str> {
        queue
            .displayed_entries()
            .iter()
            .map(|entry| entry.song_id.as_str())
            .collect()
    }

    fn adjacent_duplicate_pairs(ids: &[&str]) -> usize {
        ids.windows(2).filter(|pair| pair[0] == pair[1]).count()
    }

    #[test]
    fn add_last_appends_and_assigns_keys() {
        let mut queue = MusicQueue::new();
        assert!(queue.is_empty());
        assert_eq!(queue.len(), 0);
        assert_eq!(queue.current(), None);
        assert_eq!(queue.add_last("a", "A", false), Some(0));
        assert_eq!(queue.add_last("b", "B", false), Some(1));
        assert_eq!(queue.len(), 2);
        assert!(!queue.is_empty());
        // Nothing is selected automatically, like the Kotlin addToQueue.
        assert_eq!(queue.current_index(), None);
        assert_eq!(displayed_ids(&queue), vec!["a", "b"]);
        assert_eq!(queue.displayed_entries()[0].title, "A");
        assert_eq!(queue.original_entries(), queue.displayed_entries());
    }

    #[test]
    fn add_next_inserts_behind_current() {
        let mut queue = queue_with(&["a", "b", "c"]);
        queue.skip_to(0);
        assert_eq!(queue.add_next("x", "X", false), Some(3));
        assert_eq!(displayed_ids(&queue), vec!["a", "x", "b", "c"]);
        // The current entry keeps its place.
        assert_eq!(queue.current_key(), Some(0));
        // With no current entry the song goes to the front, like in Kotlin.
        let mut no_selection = queue_with(&["a", "b"]);
        no_selection.add_next("x", "X", false);
        assert_eq!(displayed_ids(&no_selection), vec!["x", "a", "b"]);
        assert_eq!(no_selection.current_index(), None);
    }

    #[test]
    fn prevent_duplicates_removes_other_occurrences() {
        let mut queue = queue_with(&["a", "b", "a"]);
        queue.skip_to(1); // current is "b" (key 1)
                          // Duplicate of a non-current song: old occurrences are removed first.
        assert_eq!(queue.add_last("a", "A2", true), Some(3));
        assert_eq!(displayed_ids(&queue), vec!["b", "a"]);
        assert_eq!(queue.current_key(), Some(1));

        // Duplicate of the current song: other occurrences are removed and the
        // song is not added, exactly like the Kotlin addToQueue and playNext.
        let mut queue = queue_with(&["b", "a", "b"]);
        queue.skip_to(0); // current is "b" (key 0)
        assert_eq!(queue.add_last("b", "B2", true), None);
        assert_eq!(displayed_ids(&queue), vec!["b", "a"]);
        assert_eq!(queue.current_key(), Some(0));
        assert_eq!(queue.add_next("b", "B3", true), None);
        assert_eq!(displayed_ids(&queue), vec!["b", "a"]);

        // Without the flag duplicates are kept, like the Kotlin default.
        assert_eq!(queue.add_last("b", "B4", false), Some(3));
        assert_eq!(displayed_ids(&queue), vec!["b", "a", "b"]);
    }

    #[test]
    fn remove_adjusts_current_like_kotlin() {
        // Removing a song before the current one shifts the index.
        let mut queue = queue_with(&["a", "b", "c", "d"]);
        queue.skip_to(2); // current is "c" (key 2)
        assert!(queue.remove(0)); // remove "a"
        assert_eq!(displayed_ids(&queue), vec!["b", "c", "d"]);
        assert_eq!(queue.current_key(), Some(2));
        assert_eq!(queue.current_index(), Some(1));
        // Unknown keys are ignored.
        assert!(!queue.remove(99));
        assert_eq!(queue.len(), 3);
    }

    #[test]
    fn remove_current_selects_successor() {
        // Orientation: MusicQueue.removeAt without advanceCurrentToSuccessor.
        let mut queue = queue_with(&["a", "b", "c"]);
        queue.skip_to(1); // current is "b"
        assert!(queue.remove(1));
        // The successor "c" slid into the old place and becomes current.
        assert_eq!(displayed_ids(&queue), vec!["a", "c"]);
        assert_eq!(queue.current_key(), Some(2));
        assert_eq!(queue.current_index(), Some(1));
    }

    #[test]
    fn remove_current_last_selects_predecessor() {
        let mut queue = queue_with(&["a", "b", "c"]);
        queue.skip_to(2); // current is "c", the last entry
        assert!(queue.remove(2));
        assert_eq!(displayed_ids(&queue), vec!["a", "b"]);
        // Kotlin coerces the index into the new bounds: the new last entry.
        assert_eq!(queue.current_key(), Some(1));
        assert_eq!(queue.current_index(), Some(1));
    }

    #[test]
    fn remove_only_entry_leaves_empty_queue() {
        let mut queue = queue_with(&["a"]);
        queue.skip_to(0);
        assert!(queue.remove(0));
        assert!(queue.is_empty());
        assert_eq!(queue.current_index(), None);
        assert_eq!(queue.current(), None);
    }

    #[test]
    fn move_reorders_and_current_follows() {
        let mut queue = queue_with(&["a", "b", "c", "d"]);
        queue.skip_to(1); // current is "b" (key 1)
        assert!(queue.r#move(3, 0)); // move "d" to the front
        assert_eq!(displayed_ids(&queue), vec!["d", "a", "b", "c"]);
        assert_eq!(queue.current_key(), Some(1));
        assert_eq!(queue.current_index(), Some(2));
        // Not shuffled: the original order follows the displayed order.
        assert_eq!(queue.original_entries(), queue.displayed_entries());
        // Invalid moves change nothing.
        assert!(!queue.r#move(3, 99));
        assert!(!queue.r#move(99, 0));
        assert!(!queue.r#move(3, 0)); // already at index 0
        assert_eq!(displayed_ids(&queue), vec!["d", "a", "b", "c"]);
    }

    #[test]
    fn move_current_entry_keeps_it_current() {
        let mut queue = queue_with(&["a", "b", "c"]);
        queue.skip_to(0); // current is "a"
        assert!(queue.r#move(0, 2));
        assert_eq!(displayed_ids(&queue), vec!["b", "c", "a"]);
        assert_eq!(queue.current_key(), Some(0));
        assert_eq!(queue.current_index(), Some(2));
    }

    #[test]
    fn skip_to_and_current_navigation() {
        let mut queue = queue_with(&["a", "b", "c"]);
        assert_eq!(
            queue.skip_to(1).map(|entry| entry.song_id),
            Some("b".to_string())
        );
        assert_eq!(queue.current_key(), Some(1));
        assert_eq!(
            queue.peek_next().map(|entry| entry.song_id.as_str()),
            Some("c")
        );
        // Out-of-bounds skips change nothing, like the Kotlin getOrNull.
        assert_eq!(queue.skip_to(5), None);
        assert_eq!(queue.current_key(), Some(1));
        queue.skip_to(2);
        assert_eq!(queue.peek_next(), None);
    }

    #[test]
    fn skip_next_at_end_depends_on_repeat_mode() {
        // Repeat Off: no wrap, like MusicQueue.getNext() at the last index.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::Off);
        assert_eq!(queue.skip_next(), None);
        assert_eq!(queue.current_key(), Some(1));

        // Repeat One: manual skips ignore it in the Kotlin original, too.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::One);
        assert_eq!(queue.skip_next(), None);
        assert_eq!(queue.current_key(), Some(1));

        // Repeat All: wraps to the first entry (player action NEXT).
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::All);
        assert_eq!(queue.skip_next().map(|entry| entry.key), Some(0));
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn skip_next_in_the_middle_ignores_repeat_mode() {
        for mode in [RepeatMode::Off, RepeatMode::One, RepeatMode::All] {
            let mut queue = queue_with(&["a", "b", "c"]);
            queue.skip_to(0);
            queue.set_repeat_mode(mode);
            assert_eq!(queue.skip_next().map(|entry| entry.key), Some(1));
            assert_eq!(queue.current_index(), Some(1));
        }
    }

    #[test]
    fn skip_next_without_current_selects_first() {
        // MusicQueue.getNext() maps to skipTo(currentIndex + 1) = skipTo(0).
        let mut queue = queue_with(&["a", "b"]);
        assert_eq!(queue.skip_next().map(|entry| entry.key), Some(0));
        assert_eq!(queue.current_index(), Some(0));
    }

    #[test]
    fn skip_previous_at_start_depends_on_repeat_mode() {
        // Repeat Off: MusicQueue.getPrevious() finds nothing at index -1.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(0);
        queue.set_repeat_mode(RepeatMode::Off);
        assert_eq!(queue.skip_previous(), None);
        assert_eq!(queue.current_key(), Some(0));

        // Repeat One behaves like Off for manual skips.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(0);
        queue.set_repeat_mode(RepeatMode::One);
        assert_eq!(queue.skip_previous(), None);
        assert_eq!(queue.current_key(), Some(0));

        // Repeat All: wraps to the last entry (player action PREVIOUS).
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(0);
        queue.set_repeat_mode(RepeatMode::All);
        assert_eq!(queue.skip_previous().map(|entry| entry.key), Some(1));
        assert_eq!(queue.current_index(), Some(1));
    }

    #[test]
    fn skip_previous_in_the_middle_and_without_current() {
        let mut queue = queue_with(&["a", "b", "c"]);
        queue.skip_to(2);
        assert_eq!(queue.skip_previous().map(|entry| entry.key), Some(1));
        assert_eq!(queue.current_index(), Some(1));
        // No current entry: both Kotlin sources return null.
        let mut queue = queue_with(&["a", "b"]);
        assert_eq!(queue.skip_previous(), None);
        assert_eq!(queue.current_index(), None);
    }

    #[test]
    fn advance_naturally_honors_repeat_one() {
        // DeviceConnectRemote.advanceNaturally: Repeat One selects the current
        // index again instead of going next.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::One);
        assert_eq!(queue.advance_naturally().map(|entry| entry.key), Some(1));
        assert_eq!(queue.current_index(), Some(1));

        // Repeat All wraps around at the end.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::All);
        assert_eq!(queue.advance_naturally().map(|entry| entry.key), Some(0));

        // Repeat Off stops at the last entry.
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::Off);
        assert_eq!(queue.advance_naturally(), None);
        assert_eq!(queue.current_key(), Some(1));
    }

    #[test]
    fn single_entry_queue_wraps_to_itself_with_repeat_all() {
        let mut queue = queue_with(&["a"]);
        queue.skip_to(0);
        queue.set_repeat_mode(RepeatMode::All);
        // NEXT at the last (only) entry selects index 0 again.
        assert_eq!(queue.skip_next().map(|entry| entry.key), Some(0));
        assert_eq!(queue.skip_previous().map(|entry| entry.key), Some(0));
        queue.set_repeat_mode(RepeatMode::One);
        assert_eq!(queue.advance_naturally().map(|entry| entry.key), Some(0));
        // A manual skip still ignores Repeat One, like in Kotlin.
        assert_eq!(queue.skip_next(), None);
    }

    #[test]
    fn shuffle_is_deterministic_per_seed() {
        let ids = ["a", "b", "c", "d", "e", "f", "g", "h"];
        let mut first = queue_with(&ids);
        first.skip_to(0);
        first.shuffle(42);
        let mut second = queue_with(&ids);
        second.skip_to(0);
        second.shuffle(42);
        assert_eq!(first.displayed_entries(), second.displayed_entries());
        assert!(first.is_shuffled());

        // A different seed produces a different order.
        let mut third = queue_with(&ids);
        third.skip_to(0);
        third.shuffle(1337);
        assert_ne!(first.displayed_entries(), third.displayed_entries());

        // The played prefix keeps its place, like toggleShuffle(preserveHistory).
        assert_eq!(displayed_ids(&first)[0], "a");
        assert_eq!(first.current_key(), Some(0));
        // Same entries, only reordered.
        let mut sorted: Vec<i64> = first
            .displayed_entries()
            .iter()
            .map(|entry| entry.key)
            .collect();
        sorted.sort_unstable();
        assert_eq!(sorted, vec![0, 1, 2, 3, 4, 5, 6, 7]);

        // Re-shuffling with the same seed reproduces the same order.
        let after_first = first.displayed_entries().to_vec();
        first.shuffle(42);
        assert_eq!(first.displayed_entries(), after_first.as_slice());
    }

    #[test]
    fn shuffle_without_current_shuffles_everything() {
        let mut queue = queue_with(&["a", "b", "c", "d", "e", "f"]);
        queue.shuffle(3);
        assert!(queue.is_shuffled());
        assert_eq!(queue.current_index(), None);
        assert_eq!(queue.len(), 6);
    }

    #[test]
    fn shuffle_keeps_duplicate_songs_apart() {
        // SpreadShuffle gap logic: copies of the same song id must not end up
        // adjacent when they can be separated, and not right behind the
        // current song either.
        let ids = ["x", "a", "b", "x", "c", "d", "x", "e"];
        let mut queue = queue_with(&ids);
        queue.skip_to(0); // current is the first "x"
        queue.shuffle(7);
        let displayed = displayed_ids(&queue);
        assert_eq!(displayed[0], "x"); // history prefix kept
        assert_eq!(adjacent_duplicate_pairs(&displayed), 0);
    }

    #[test]
    fn unshuffle_restores_original_order_behind_history() {
        let ids = ["a", "b", "c", "d", "e", "f"];
        let mut queue = queue_with(&ids);
        queue.skip_to(2); // current is "c"
        queue.shuffle(99);
        assert!(queue.is_shuffled());
        let shuffled = displayed_ids(&queue);
        assert_eq!(&shuffled[..3], &["a", "b", "c"]); // history prefix kept
        queue.unshuffle();
        assert!(!queue.is_shuffled());
        assert_eq!(displayed_ids(&queue), ids);
        assert_eq!(queue.current_key(), Some(2));
        assert_eq!(queue.current_index(), Some(2));
        // The original order was adopted as displayed order, like in Kotlin.
        assert_eq!(queue.original_entries(), queue.displayed_entries());
        // Unshuffling an unshuffled queue is a no-op.
        queue.unshuffle();
        assert_eq!(displayed_ids(&queue), ids);
    }

    #[test]
    fn add_next_while_shuffled_inserts_behind_current_in_both_orders() {
        let mut queue = queue_with(&["a", "b", "c", "d"]);
        queue.skip_to(1);
        queue.shuffle(31);
        let current_key = queue.current_key().unwrap();
        queue.add_next("x", "X", false);
        // Displayed: right behind the current entry.
        let current_index = queue.current_index().unwrap();
        assert_eq!(queue.displayed_entries()[current_index + 1].song_id, "x");
        // Original: right behind the current entry's original position.
        let original_index = queue
            .original_entries()
            .iter()
            .position(|entry| entry.key == current_key)
            .unwrap();
        assert_eq!(queue.original_entries()[original_index + 1].song_id, "x");
        assert_eq!(queue.current_key(), Some(current_key));
    }

    #[test]
    fn remove_while_shuffled_updates_both_orders() {
        let mut queue = queue_with(&["a", "b", "c", "d", "e"]);
        queue.skip_to(1);
        queue.shuffle(17);
        let removed_key = queue.displayed_entries()[3].key;
        assert!(queue.remove(removed_key));
        assert_eq!(queue.len(), 4);
        assert!(!queue
            .displayed_entries()
            .iter()
            .any(|entry| entry.key == removed_key));
        assert!(!queue
            .original_entries()
            .iter()
            .any(|entry| entry.key == removed_key));
        // Both orders hold the same set of keys.
        let mut displayed_keys: Vec<i64> = queue
            .displayed_entries()
            .iter()
            .map(|entry| entry.key)
            .collect();
        let mut original_keys: Vec<i64> = queue
            .original_entries()
            .iter()
            .map(|entry| entry.key)
            .collect();
        displayed_keys.sort_unstable();
        original_keys.sort_unstable();
        assert_eq!(displayed_keys, original_keys);
        // The current entry before the removed one is untouched.
        assert_eq!(queue.current_key(), Some(1));
    }

    #[test]
    fn snapshot_restore_roundtrip() {
        let mut queue = queue_with(&["a", "b", "c", "d", "e"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::All);
        queue.shuffle(2024);
        let snapshot = queue.snapshot();
        assert_eq!(snapshot.current_key, Some(1));
        assert!(snapshot.shuffled);

        // Mutate heavily, then restore.
        queue.add_last("f", "F", false);
        queue.remove(0);
        queue.skip_to(0);
        queue.unshuffle();
        queue.set_repeat_mode(RepeatMode::Off);
        queue.restore(&snapshot);

        assert_eq!(queue.displayed_entries(), snapshot.displayed.as_slice());
        assert_eq!(queue.original_entries(), snapshot.original.as_slice());
        assert_eq!(queue.current_key(), snapshot.current_key);
        assert_eq!(queue.is_shuffled(), snapshot.shuffled);
        // The repeat mode is player state and not part of the snapshot, like in
        // Kotlin; the restore leaves it untouched.
        assert_eq!(queue.repeat_mode(), RepeatMode::Off);

        // The queue works normally after the restore.
        let expected_key = snapshot.displayed[2].key;
        assert_eq!(queue.skip_next().map(|entry| entry.key), Some(expected_key));
    }

    #[test]
    fn restore_keeps_key_counter_above_restored_keys() {
        let queue = queue_with(&["a", "b", "c"]);
        let snapshot = queue.snapshot();
        let mut other = MusicQueue::new();
        other.restore(&snapshot);
        // New entries continue after the restored keys, like the Kotlin
        // nextEntryKey = maxOf(nextEntryKey, key + 1).
        assert_eq!(other.add_last("d", "D", false), Some(3));
    }

    #[test]
    fn clear_empties_the_queue() {
        let mut queue = queue_with(&["a", "b"]);
        queue.skip_to(1);
        queue.set_repeat_mode(RepeatMode::All);
        queue.shuffle(5);
        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(queue.current_index(), None);
        assert!(!queue.is_shuffled());
        // The repeat mode is player state and survives, keys keep counting.
        assert_eq!(queue.repeat_mode(), RepeatMode::All);
        assert_eq!(queue.add_last("c", "C", false), Some(2));
    }

    #[test]
    fn empty_queue_is_robust() {
        let mut queue = MusicQueue::new();
        assert_eq!(queue.len(), 0);
        assert!(queue.is_empty());
        assert_eq!(queue.current(), None);
        assert_eq!(queue.current_index(), None);
        assert_eq!(queue.current_key(), None);
        assert_eq!(queue.peek_next(), None);
        assert_eq!(queue.skip_next(), None);
        assert_eq!(queue.skip_previous(), None);
        assert_eq!(queue.advance_naturally(), None);
        assert_eq!(queue.skip_to(0), None);
        assert!(!queue.remove(0));
        assert!(!queue.r#move(0, 0));
        // Shuffle and unshuffle are no-ops on an empty queue, like toggleShuffle.
        queue.shuffle(1);
        assert!(!queue.is_shuffled());
        queue.unshuffle();
        queue.set_repeat_mode(RepeatMode::All);
        assert_eq!(queue.skip_next(), None);
        assert_eq!(queue.skip_previous(), None);
        // Snapshot and restore of an empty queue work.
        let snapshot = queue.snapshot();
        assert!(snapshot.displayed.is_empty());
        assert!(snapshot.original.is_empty());
        assert_eq!(snapshot.current_key, None);
        assert!(!snapshot.shuffled);
        queue.restore(&snapshot);
        assert!(queue.is_empty());
        queue.clear();
        assert!(queue.is_empty());
        // Adding to an empty queue works and selects nothing automatically.
        assert_eq!(queue.add_last("a", "A", false), Some(0));
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.current_index(), None);
    }
}
