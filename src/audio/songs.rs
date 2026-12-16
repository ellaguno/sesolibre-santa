//! Villancicos de dominio público y el arreglista que los orquesta.
//!
//! La melodía se escribe como `nota:duración` (en negras; la duración se
//! hereda si se omite), los acordes como `acorde:duración`. `|` es decorativo.

use super::bank::Inst;

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Calm,
    Bright,
}

struct Song {
    title: &'static str,
    bpm: f32,
    /// Tiempos por compás y tiempos de anacrusa.
    meter: (f32, f32),
    /// Semitonos que se sube la melodía escrita.
    shift: i32,
    style: Style,
    melody: &'static str,
    chords: &'static str,
}

const SONGS: &[Song] = &[
    Song {
        title: "Adeste fideles",
        bpm: 104.0,
        meter: (4.0, 1.0),
        shift: 0,
        style: Style::Calm,
        melody: "g4:1 | g4:2 d4:1 g4 | a4:2 d4:2 | b4:1 a4 b4 c5 | b4:2 a4:1 g4 | g4:2 f#4:1 e4 | f#4 g4 a4 b4 | f#4:2 e4:1.5 d4:.5 | d4:3 r:1 |
                 d5:2 c5:1 b4 | c5:2 b4:2 | a4:1 b4 g4 a4 | f#4:1.5 e4:.5 d4:1 g4 | g4 f#4 g4 a4 | g4:2 d4:1 b4 | b4 a4 b4 c5 | b4:2 a4:1 b4 |
                 c5 b4 a4 g4 | f#4:2 g4:1 c5 | b4:2 a4:1.5 g4:.5 | g4:3",
        chords: "N:1 | G:4 | D:4 | G:4 | G:2 D:1 G:1 | Em:2 D:1 A:1 | D:1 G:1 D:1 G:1 | D:2 A7:2 | D:4 |
                 G:4 | D7:2 G:2 | D:2 Em:1 D:1 | D:3 G:1 | G:4 | G:4 | G:4 | G:2 D:2 |
                 C:1 G:1 D:1 Em:1 | D:2 G:1 C:1 | G:2 D7:2 | G:3",
    },
    Song {
        title: "Jingle Bells",
        bpm: 176.0,
        meter: (4.0, 0.0),
        shift: 12,
        style: Style::Bright,
        melody: "g3:1 e4 d4 c4 | g3:3 g3:.5 g3 | g3:1 e4 d4 c4 | a3:4 | a3:1 f4 e4 d4 | b3:4 | g4:1 g4 f4 d4 | e4:4 |
                 g3:1 e4 d4 c4 | g3:4 | g3:1 e4 d4 c4 | a3:3 a3:1 | a3 f4 e4 d4 | g4 g4 g4 g4 | a4 g4 f4 d4 | c4:2 g4:2 |
                 e4:1 e4 e4:2 | e4:1 e4 e4:2 | e4:1 g4 c4:1.5 d4:.5 | e4:4 | f4:1 f4 f4:1.5 f4:.5 | f4:1 e4 e4 e4:.5 e4 | e4:1 d4 d4 e4 | d4:2 g4:2 |
                 e4:1 e4 e4:2 | e4:1 e4 e4:2 | e4:1 g4 c4:1.5 d4:.5 | e4:4 | f4:1 f4 f4:1.5 f4:.5 | f4:1 e4 e4 e4:.5 e4 | g4:1 g4 f4 d4 | c4:4",
        chords: "C:4 | C:4 | C:4 | F:4 | F:4 | G:4 | G7:4 | C:4 | C:4 | C:4 | C:4 | F:4 | F:4 | C:4 | G7:4 | C:2 G7:2 |
                 C:4 | C:4 | C:4 | C:4 | F:4 | C:4 | D7:4 | G7:4 | C:4 | C:4 | C:4 | C:4 | F:4 | C:4 | G7:4 | C:4",
    },
    Song {
        title: "Noche de paz",
        bpm: 86.0,
        meter: (3.0, 0.0),
        shift: 0,
        style: Style::Calm,
        melody: "g4:1.5 a4:.5 g4:1 | e4:3 | g4:1.5 a4:.5 g4:1 | e4:3 | d5:2 d5:1 | b4:3 | c5:2 c5:1 | g4:3 |
                 a4:2 a4:1 | c5:1.5 b4:.5 a4:1 | g4:1.5 a4:.5 g4:1 | e4:3 | a4:2 a4:1 | c5:1.5 b4:.5 a4:1 | g4:1.5 a4:.5 g4:1 | e4:3 |
                 d5:2 d5:1 | f5:1.5 d5:.5 b4:1 | c5:3 | e5:3 | c5:1 g4 e4 | g4:1.5 f4:.5 d4:1 | c4:5 r:1",
        chords: "C:12 | G:6 | C:6 | F:6 | C:6 | F:6 | C:6 | G7:6 | C:6 | C:3 | G7:3 | C:6",
    },
    Song {
        title: "Deck the Halls",
        bpm: 138.0,
        meter: (4.0, 0.0),
        shift: 12,
        style: Style::Bright,
        melody: "g4:1.5 f4:.5 e4:1 d4 | c4 d4 e4 c4 | d4:.5 e4 f4 d4 e4:1.5 d4:.5 | c4:1 b3 c4:2 |
                 g4:1.5 f4:.5 e4:1 d4 | c4 d4 e4 c4 | d4:.5 e4 f4 d4 e4:1.5 d4:.5 | c4:1 b3 c4:2 |
                 d4:1.5 e4:.5 f4:1 d4 | e4:1.5 f4:.5 g4:1 d4 | e4:.5 f#4 g4:1 a4:.5 b4 c5:1 | b4 a4 g4:2 |
                 g4:1.5 f4:.5 e4:1 d4 | c4 d4 e4 c4 | a4:.5 a4 a4 a4 g4:1.5 f4:.5 | e4:1 d4 c4:2",
        chords: "C:4 | C:4 | G7:2 C:1 G7:1 | C:1 G7:1 C:2 | C:4 | C:4 | G7:2 C:1 G7:1 | C:1 G7:1 C:2 |
                 G7:4 | C:3 G:1 | C:1 D7:1 G:2 | G:1 D7:1 G7:2 | C:4 | C:4 | F:2 C:1 G7:1 | C:1 G7:1 C:2",
    },
    Song {
        title: "We Wish You a Merry Christmas",
        bpm: 150.0,
        meter: (3.0, 1.0),
        shift: 12,
        style: Style::Bright,
        melody: "d4:1 | g4:1 g4:.5 a4 g4 f#4 | e4:1 e4 e4 | a4:1 a4:.5 b4 a4 g4 | f#4:1 d4 d4 | b4:1 b4:.5 c5 b4 a4 | g4:1 e4 d4:.5 d4 | e4:1 a4 f#4 | g4:2 d4:1 |
                 g4 g4 g4 | f#4:2 f#4:1 | g4 f#4 e4 | d4:2 a4:1 | b4 a4 g4 | d5 d4 d4:.5 d4 | e4:1 a4 f#4 | g4:3",
        chords: "N:1 | G:3 | C:3 | A7:3 | D:3 | B7:3 | Em:3 | Am:2 D7:1 | G:3 | G:3 | D:3 | A7:3 | D:3 | G:3 | D:3 | Am:2 D7:1 | G:3",
    },
    Song {
        title: "Joy to the World",
        bpm: 152.0,
        meter: (4.0, 0.0),
        shift: 0,
        style: Style::Bright,
        melody: "c5:2 b4:1.5 a4:.5 | g4:3 f4:1 | e4:2 d4:2 | c4:3 g4:1 | a4:3 a4:1 | b4:3 b4:1 | c5:3 c5:1 | c5 b4 a4 g4 |
                 g4:1.5 f4:.5 e4:1 c5 | c5 b4 a4 g4 | g4:1.5 f4:.5 e4:1 e4 | e4 e4 e4 e4:.5 f4 | g4:3 f4:.5 e4 | d4:1 d4 d4 d4:.5 e4 | f4:3 e4:.5 d4 |
                 c4:1 c5:2 a4:1 | g4:1.5 f4:.5 e4:1 f4 | e4:2 d4:2 | c4:4",
        chords: "C:4 | C:3 F:1 | C:2 G7:2 | C:4 | F:4 | G:4 | C:4 | C:4 | C:4 | C:4 | C:4 | C:4 | C:4 | G:4 | G7:4 | C:3 F:1 | C:4 | C:2 G7:2 | C:4",
    },
];

pub struct Event {
    /// Segundos desde el inicio de la canción.
    pub t: f32,
    pub dur: f32,
    pub inst: Inst,
    pub midi: f32,
    pub vel: f32,
    /// -1 izquierda .. 1 derecha.
    pub pan: f32,
}

pub struct Arrangement {
    pub title: &'static str,
    pub events: Vec<Event>,
    /// Duración total con la cola del acorde final.
    pub length: f32,
}

pub fn count() -> usize {
    SONGS.len()
}

fn tokens(text: &str) -> impl Iterator<Item = (&str, f32)> + '_ {
    let mut last = 1.0;
    text.split_whitespace().filter(|t| *t != "|").map(move |t| {
        let (name, dur) = match t.split_once(':') {
            Some((n, d)) => (n, d.parse().unwrap_or_else(|_| panic!("duración inválida: {t}"))),
            None => (t, last),
        };
        last = dur;
        (name, dur)
    })
}

fn pitch_class(name: &str) -> (i32, &str) {
    let mut chars = name.chars();
    let base = match chars.next().map(|c| c.to_ascii_lowercase()) {
        Some('c') => 0,
        Some('d') => 2,
        Some('e') => 4,
        Some('f') => 5,
        Some('g') => 7,
        Some('a') => 9,
        Some('b') => 11,
        _ => panic!("nota inválida: {name}"),
    };
    let rest = &name[1..];
    match rest.chars().next() {
        Some('#') => (base + 1, &rest[1..]),
        Some('b') => (base - 1, &rest[1..]),
        _ => (base, rest),
    }
}

/// (inicio en tiempos, duración, nota MIDI o silencio).
fn melody(text: &str) -> Vec<(f32, f32, Option<i32>)> {
    let mut t = 0.0;
    tokens(text)
        .map(|(name, dur)| {
            let note = (name != "r").then(|| {
                let (pc, octave) = pitch_class(name);
                pc + 12 * (octave.parse::<i32>().unwrap_or_else(|_| panic!("octava inválida: {name}")) + 1)
            });
            t += dur;
            (t - dur, dur, note)
        })
        .collect()
}

/// (inicio, duración, tónica 0..11 e intervalos) de cada acorde.
fn chords(text: &str) -> Vec<(f32, f32, Option<(i32, &'static [i32])>)> {
    let mut t = 0.0;
    tokens(text)
        .map(|(name, dur)| {
            let chord = (name != "N").then(|| {
                let (root, quality) = pitch_class(name);
                let tones: &[i32] = match quality {
                    "" => &[0, 4, 7],
                    "m" => &[0, 3, 7],
                    "7" => &[0, 4, 7, 10],
                    "m7" => &[0, 3, 7, 10],
                    _ => panic!("acorde inválido: {name}"),
                };
                (root.rem_euclid(12), tones)
            });
            t += dur;
            (t - dur, dur, chord)
        })
        .collect()
}

/// Lleva una clase de nota al registro que empieza en `low`.
fn place(pc: i32, low: i32) -> i32 {
    low + (pc - low).rem_euclid(12)
}

pub fn arrange(index: usize) -> Arrangement {
    let song = &SONGS[index % SONGS.len()];
    let spb = 60.0 / song.bpm;
    let mel = melody(song.melody);
    let chd = chords(song.chords);
    let total = mel.last().map_or(0.0, |m| m.0 + m.1).max(chd.last().map_or(0.0, |c| c.0 + c.1));
    let (bar, pickup) = song.meter;
    let bars = ((total - pickup) / bar).ceil() as usize;
    let chord_at = |beat: f32| chd.iter().rev().find(|c| c.0 <= beat + 1e-3).and_then(|c| c.2);
    let calm = song.style == Style::Calm;
    let mut ev: Vec<Event> = Vec::new();
    let mut add = |beat: f32, dur: f32, inst: Inst, midi: i32, vel: f32, pan: f32| {
        ev.push(Event { t: beat * spb, dur: dur * spb, inst, midi: midi as f32, vel, pan });
    };

    for verse in 0..2 {
        // La segunda vuelta entra en el compás siguiente al final de la primera.
        let base = verse as f32 * (pickup + bars as f32 * bar);
        // Melodía: vibráfono y arpa primero; flauta y violines después.
        for &(t, dur, note) in &mel {
            let Some(n) = note else { continue };
            let n = n + song.shift;
            if verse == 0 {
                add(base + t, dur, Inst::Vibes, n, 0.80, -0.15);
                add(base + t, dur, Inst::Harp, n, 0.32, 0.25);
            } else {
                add(base + t, dur, Inst::Flute, n, 0.62, 0.15);
                add(base + t, dur, Inst::Violin, n, 0.36, -0.35);
                add(base + t, dur, Inst::Vibes, n + 12, 0.28, -0.1);
            }
        }
        // Arpa: arpegios sobre cada acorde.
        let step = if song.bpm > 130.0 { 1.0 } else { 0.5 };
        let mut k = 0usize;
        let mut beat = pickup;
        while beat < total - 1e-3 {
            if let Some((root, tones)) = chord_at(beat) {
                let r = place(root, 45);
                let (third, fifth) = (tones[1], tones[2]);
                let pattern = [r, r + fifth, r + 12, r + 12 + third, r + 12 + fifth, r + 12 + third, r + 12, r + fifth];
                let in_bar = ((beat - pickup) / step).round() as usize % (bar / step) as usize;
                if in_bar == 0 {
                    k = 0;
                }
                add(base + beat, step * 2.0, Inst::Harp, pattern[k % pattern.len()], if in_bar == 0 { 0.34 } else { 0.24 }, 0.4);
                k += 1;
            }
            beat += step;
        }
        for b in 0..bars {
            let start = pickup + b as f32 * bar;
            if start >= total - 1e-3 {
                break;
            }
            let len = bar.min(total - start);
            let Some((root, tones)) = chord_at(start) else { continue };
            // Bajo.
            let low = place(root, 36);
            if calm {
                add(base + start, len + 0.2, Inst::Cello, low, 0.22, 0.1);
            } else {
                add(base + start, 1.0, Inst::Pizz, low, 0.75, 0.1);
                if bar == 4.0 {
                    let (r2, t2) = chord_at(start + 2.0).unwrap_or((root, tones));
                    add(base + start + 2.0, 1.0, Inst::Pizz, place(r2 + t2[2], 36), 0.55, 0.1);
                }
            }
            // Colchón de cuerdas, que sigue los cambios de acorde dentro del compás.
            let mut at = start;
            while at < start + len - 1e-3 {
                let next = chd.iter().map(|c| c.0).find(|s| *s > at + 1e-3).unwrap_or(total).min(start + len);
                if let Some((r, t)) = chord_at(at) {
                    let d = next - at + 0.25;
                    add(base + at, d, Inst::Viola, place(r + t[1], 55), if verse == 0 { 0.16 } else { 0.20 }, -0.5);
                    add(base + at, d, Inst::Viola, place(r + t[2], 52), if verse == 0 { 0.14 } else { 0.18 }, 0.5);
                    if verse == 1 {
                        add(base + at, d, Inst::Violin, place(r, 64), 0.14, -0.6);
                        if calm {
                            add(base + at, d, Inst::Horn, place(r + t[2], 50), 0.10, 0.6);
                        }
                    }
                }
                at = next;
            }
            // Campanas cada dos compases en la segunda vuelta.
            if verse == 1 && b % 2 == 0 {
                add(base + start, bar * 2.0, Inst::Bells, place(root, 60), 0.30, 0.0);
            }
        }
    }

    // Final: el último acorde desgranado en el arpa, con campana y carillón.
    let end = 2.0 * (pickup + bars as f32 * bar);
    let (root, tones) = chd.iter().rev().find_map(|c| c.2).unwrap_or((0, &[0, 4, 7]));
    let r = place(root, 48);
    for (i, n) in [r - 12, r, r + tones[1], r + tones[2], r + 12, r + 12 + tones[1], r + 12 + tones[2], r + 24].into_iter().enumerate() {
        add(end + i as f32 * 0.09 / spb, 4.0 / spb, Inst::Harp, n, 0.45, 0.3);
    }
    add(end, 5.0 / spb, Inst::Bells, place(root, 60), 0.40, 0.0);
    add(end, 5.0 / spb, Inst::Cello, place(root, 36), 0.30, 0.1);
    add(end, 5.0 / spb, Inst::Viola, place(root + tones[1], 55), 0.20, -0.5);
    add(end + 0.3 / spb, 7.0 / spb, Inst::Chimes, 60, 0.35, 0.5);
    ev.sort_by(|a, b| a.t.total_cmp(&b.t));
    Arrangement { title: song.title, length: end * spb + 9.0, events: ev }
}

/// Melodía sola, para comprobar notas: (segundos, duración, MIDI).
pub fn melody_line(index: usize) -> Vec<(f32, f32, f32)> {
    let song = &SONGS[index % SONGS.len()];
    let spb = 60.0 / song.bpm;
    melody(song.melody).into_iter().filter_map(|(t, d, n)| n.map(|n| (t * spb, d * spb, (n + song.shift) as f32))).collect()
}
