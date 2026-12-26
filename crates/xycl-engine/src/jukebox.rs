//! Single-player jukeboxes following Minecraft 26.4.
//!
//! The client blockstate of `minecraft:jukebox` has a single variant (the HAS_RECORD and
//! PLAYLIST_MODE properties are not sent to clients), so the stored disc, current song,
//! play ticks and playlist position live out-of-band in [`Jukebox`] entries kept by the
//! engine loop. Implemented 26.4 behavior: 23 music discs with their jukebox_song lengths
//! and comparator outputs; playback stops `lengthTicks + 20` ticks after insertion; with
//! a record present every use pops it out; a `jukebox_containers` block above the jukebox
//! enables playlist mode (pull the next disc, swap on song end, replay when no disc is
//! left). The jukebox menu, particles, sound attenuation and strong power are not modelled.
use crate::LocalStack;

/// `(id, length_in_seconds, comparator_output)` from 26.4 `jukebox_song` data.
pub const SONGS: [(&str, f32, i32); 23] = [
    ("11", 71.0, 11),
    ("13", 178.0, 1),
    ("5", 178.0, 15),
    ("blocks", 345.0, 3),
    ("bounce", 234.0, 8),
    ("cat", 185.0, 2),
    ("chirp", 185.0, 4),
    ("creator", 176.0, 12),
    ("creator_music_box", 73.0, 11),
    ("far", 174.0, 5),
    ("flurry", 154.0, 7),
    ("lava_chicken", 134.0, 9),
    ("mall", 197.0, 6),
    ("mellohi", 96.0, 7),
    ("otherside", 195.0, 14),
    ("pigstep", 149.0, 13),
    ("precipice", 299.0, 13),
    ("relic", 218.0, 14),
    ("stal", 150.0, 8),
    ("strad", 188.0, 9),
    ("tears", 175.0, 10),
    ("wait", 238.0, 12),
    ("ward", 251.0, 10),
];

/// 26.4 `#minecraft:jukebox_containers`: the blocks that enable playlist mode above a jukebox.
pub fn is_playlist_container(name: &str) -> bool {
    matches!(
        name,
        "minecraft:chest"
            | "minecraft:trapped_chest"
            | "minecraft:copper_chest"
            | "minecraft:exposed_copper_chest"
            | "minecraft:weathered_copper_chest"
            | "minecraft:oxidized_copper_chest"
            | "minecraft:waxed_copper_chest"
            | "minecraft:waxed_exposed_copper_chest"
            | "minecraft:waxed_weathered_copper_chest"
            | "minecraft:waxed_oxidized_copper_chest"
    )
}

/// Song id for a music disc item id, e.g. `minecraft:music_disc_cat` -> `cat`.
pub fn song_for_item(item: &str) -> Option<&'static str> {
    let name = item.strip_prefix("minecraft:music_disc_")?;
    SONGS.iter().find(|(id, _, _)| *id == name).map(|(id, _, _)| *id)
}

pub fn is_music_disc(item: &str) -> bool { song_for_item(item).is_some() }

/// `JukeboxSong.lengthInTicks`: ceil(lengthInSeconds * 20).
pub fn length_ticks(song: &str) -> Option<i64> {
    SONGS.iter().find(|(id, _, _)| *id == song).map(|(_, seconds, _)| (*seconds * 20.0).ceil() as i64)
}

/// `JukeboxSongPlayer.hasFinished`: ticks >= lengthInTicks + 20.
pub fn finished(ticks: i64, song: &str) -> bool {
    ticks >= length_ticks(song).unwrap_or(0) + 20
}

/// Comparator output of a stored disc (`JukeboxBlockEntity.getComparatorOutput`).
pub fn comparator_output(item: &str) -> i32 {
    song_for_item(item)
        .and_then(|song| SONGS.iter().find(|(id, _, _)| *id == song).map(|(_, _, out)| *out))
        .unwrap_or(0)
}

/// Sound event id played by `levelEvent 1010` for a song.
pub fn sound_event(song: &str) -> String { format!("minecraft:music_disc.{song}") }

/// `JukeboxBlockEntity.findNextPlaylistPosition`: first music disc in the container after
/// `start` (cyclically, including `start` itself last).
pub fn find_next_disc(slots: &[Option<LocalStack>], start: i32) -> Option<usize> {
    let size = slots.len();
    if size == 0 { return None; }
    let size_i = size as i32;
    let start_index = start.clamp(-1, size_i);
    for offset in 1..=size_i {
        let slot = ((start_index + offset).rem_euclid(size_i)) as usize;
        if slots[slot].as_ref().map(|s| is_music_disc(&s.item)).unwrap_or(false) {
            return Some(slot);
        }
    }
    None
}

/// Out-of-band jukebox block-entity state (the blockstate only has facing-free single variant).
#[derive(Clone)]
pub struct Jukebox {
    pub stack: Option<LocalStack>,
    pub song: Option<String>,
    pub ticks: i64,
    pub playlist_pos: i32,
}

impl Jukebox {
    pub fn new() -> Self {
        Self { stack: None, song: None, ticks: 0, playlist_pos: -1 }
    }

    pub fn from_parts(stack: Option<LocalStack>, song: Option<String>, ticks: i64, playlist_pos: i32) -> Self {
        let song = song.or_else(|| stack.as_ref().and_then(|s| song_for_item(&s.item)).map(str::to_string));
        Self { stack, song, ticks: ticks.max(0), playlist_pos }
    }

    pub fn play(&mut self, song: String) {
        self.song = Some(song);
        self.ticks = 0;
    }

    pub fn stop(&mut self) {
        self.song = None;
        self.ticks = 0;
    }

    /// `JukeboxBlockEntity.setTheItem`: replace the disc and start (or stop) playback.
    /// Returns the started song id for the caller to play the music event.
    pub fn set_item(&mut self, stack: Option<LocalStack>) -> Option<String> {
        self.stack = stack;
        match self.stack.as_ref().and_then(|s| song_for_item(&s.item)) {
            Some(song) => {
                let song = song.to_string();
                self.play(song.clone());
                Some(song)
            }
            None => {
                self.stop();
                None
            }
        }
    }

    pub fn comparator_output(&self) -> i32 {
        self.stack.as_ref().map(|s| comparator_output(&s.item)).unwrap_or(0)
    }
}

/// What happened in a jukebox tick.
pub enum Tick {
    Idle,
    Finished,
    Played(String),
}

/// Advance one game tick. `chest` is the container directly above when it is a
/// `jukebox_containers` block (playlist mode); `None` outside playlist mode.
fn advance_playlist(jukebox: &mut Jukebox, container: &mut [Option<LocalStack>]) -> Tick {
    if let Some(slot) = find_next_disc(container, jukebox.playlist_pos) {
        let next = container[slot].take();
        container[slot] = jukebox.stack.take();
        jukebox.playlist_pos = slot as i32;
        return match jukebox.set_item(next) {
            Some(song) => Tick::Played(song),
            None => Tick::Idle,
        };
    }
    // tryToAdvancePlaylist(true): no next disc, replay the current one.
    let current = jukebox.stack.clone();
    match jukebox.set_item(current) {
        Some(song) => Tick::Played(song),
        None => Tick::Idle,
    }
}

pub fn tick(jukebox: &mut Jukebox, mut chest: Option<&mut Vec<Option<LocalStack>>>) -> Tick {
    if let Some(song) = jukebox.song.clone() {
        if finished(jukebox.ticks, &song) {
            jukebox.stop();
            // 26.4 stop() -> onSongChanged: playlist mode advances (or replays) in the same tick.
            if let Some(container) = chest.as_deref_mut() {
                return advance_playlist(jukebox, container);
            }
            return Tick::Finished;
        }
        jukebox.ticks += 1;
        return Tick::Idle;
    }
    let current_is_disc = jukebox.stack.as_ref().map(|s| is_music_disc(&s.item)).unwrap_or(false);
    let Some(container) = chest.as_deref_mut() else { return Tick::Idle; };
    if jukebox.stack.is_some() && !current_is_disc { return Tick::Idle; }
    advance_playlist(jukebox, container)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc(item: &str) -> Option<LocalStack> {
        Some(LocalStack { item: item.to_string(), count: 1, ..Default::default() })
    }

    #[test]
    fn song_table_matches_26_4_records() {
        assert_eq!(SONGS.len(), 23);
        assert_eq!(song_for_item("minecraft:music_disc_cat"), Some("cat"));
        assert_eq!(song_for_item("minecraft:music_disc_5"), Some("5"));
        assert_eq!(song_for_item("minecraft:music_disc_pigstep"), Some("pigstep"));
        assert_eq!(song_for_item("minecraft:music_disc_stone"), None);
        assert_eq!(song_for_item("minecraft:diamond"), None);
        assert_eq!(length_ticks("cat"), Some(3700));
        assert_eq!(length_ticks("steve"), None);
        assert!(!finished(3719, "cat"));
        assert!(finished(3720, "cat"));
        assert_eq!(comparator_output("minecraft:music_disc_5"), 15);
        assert_eq!(comparator_output("minecraft:music_disc_otherside"), 14);
        assert_eq!(comparator_output("minecraft:music_disc_13"), 1);
        assert_eq!(comparator_output("minecraft:stone"), 0);
        assert_eq!(sound_event("cat"), "minecraft:music_disc.cat");
    }

    #[test]
    fn records_play_for_their_length_and_stop() {
        let mut jukebox = Jukebox::new();
        assert_eq!(jukebox.set_item(disc("minecraft:music_disc_cat")), Some("cat".to_string()));
        assert_eq!(jukebox.comparator_output(), 2);
        for _ in 0..3720 {
            assert!(matches!(tick(&mut jukebox, None), Tick::Idle));
            assert_eq!(jukebox.song.as_deref(), Some("cat"));
        }
        assert!(matches!(tick(&mut jukebox, None), Tick::Finished));
        assert!(jukebox.song.is_none());
        assert!(jukebox.stack.is_some());
        // No playlist container above: the finished disc stays stopped but keeps its signal.
        assert!(matches!(tick(&mut jukebox, None), Tick::Idle));
        assert!(jukebox.song.is_none());
        assert_eq!(jukebox.comparator_output(), 2);
        // A non-disc item stops playback and has no comparator output.
        assert_eq!(jukebox.set_item(disc("minecraft:stone")), None);
        assert_eq!(jukebox.comparator_output(), 0);
    }

    #[test]
    fn playlist_pulls_swaps_and_replays_discs() {
        let mut chest = vec![None; 27];
        chest[3] = disc("minecraft:music_disc_13");
        chest[7] = disc("minecraft:music_disc_5");
        chest[9] = disc("minecraft:stone");
        let mut jukebox = Jukebox::new();
        match tick(&mut jukebox, Some(&mut chest)) {
            Tick::Played(song) => assert_eq!(song, "13"),
            _ => panic!("expected the chest's first disc"),
        }
        assert_eq!(jukebox.playlist_pos, 3);
        assert!(chest[3].is_none());
        assert_eq!(jukebox.song.as_deref(), Some("13"));
        // Let song 13 finish (178s -> 3560 ticks + 20).
        for _ in 0..3580 { assert!(matches!(tick(&mut jukebox, Some(&mut chest)), Tick::Idle)); }
        // 26.4 playlist mode: finishing stops the song and immediately advances in the same tick.
        match tick(&mut jukebox, Some(&mut chest)) {
            Tick::Played(song) => assert_eq!(song, "5"),
            _ => panic!("expected the next playlist disc"),
        }
        assert_eq!(jukebox.playlist_pos, 7);
        assert_eq!(chest[7].as_ref().unwrap().item, "minecraft:music_disc_13");
        assert_eq!(jukebox.stack.as_ref().unwrap().item, "minecraft:music_disc_5");
        assert_eq!(jukebox.comparator_output(), 15);
        // Song 5 is also 178s; after it ends the search from 7 wraps back to slot 7.
        for _ in 0..3580 { assert!(matches!(tick(&mut jukebox, Some(&mut chest)), Tick::Idle)); }
        match tick(&mut jukebox, Some(&mut chest)) {
            Tick::Played(song) => assert_eq!(song, "13"),
            _ => panic!("expected wrap-around to the previous disc"),
        }
        assert_eq!(jukebox.playlist_pos, 7);
        assert_eq!(chest[7].as_ref().unwrap().item, "minecraft:music_disc_5");
        assert!(chest[3].is_none());
        assert_eq!(chest[9].as_ref().unwrap().item, "minecraft:stone");
        // Without a next disc the current song is replayed, not stopped.
        let mut solo = vec![None; 27];
        let mut jukebox = Jukebox::new();
        jukebox.set_item(disc("minecraft:music_disc_cat"));
        for _ in 0..3720 { assert!(!matches!(tick(&mut jukebox, Some(&mut solo)), Tick::Played(_))); }
        assert!(matches!(tick(&mut jukebox, Some(&mut solo)), Tick::Played(ref s) if s == "cat"));
        assert_eq!(jukebox.ticks, 0);
    }

    #[test]
    fn playlist_containers_and_next_disc_search_follow_26_4() {
        assert!(is_playlist_container("minecraft:chest"));
        assert!(is_playlist_container("minecraft:trapped_chest"));
        assert!(is_playlist_container("minecraft:waxed_oxidized_copper_chest"));
        assert!(!is_playlist_container("minecraft:barrel"));
        assert!(!is_playlist_container("minecraft:hopper"));
        assert!(!is_playlist_container("minecraft:stone"));
        let mut slots = vec![None; 5];
        slots[1] = disc("minecraft:music_disc_cat");
        slots[4] = disc("minecraft:music_disc_mall");
        assert_eq!(find_next_disc(&slots, -1), Some(1));
        assert_eq!(find_next_disc(&slots, 1), Some(4));
        assert_eq!(find_next_disc(&slots, 4), Some(1));
        assert_eq!(find_next_disc(&slots, 0), Some(1));
        assert_eq!(find_next_disc(&[], -1), None);
    }
}