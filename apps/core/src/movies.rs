//! Films and shows, in the order that people look for them.

use std::{cmp::Reverse, collections::HashMap};

use crate::Media;

/// More than this counts as the whole film, because few people watch the names
/// at the end.
const FINISHED: f64 = 0.93;
const STARTED: f64 = 0.01;

/// The same film can be on several devices. The best one to play is first.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Title {
    pub key: String,
    pub title: String,
    pub copies: Vec<Media>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Season {
    pub number: i64,
    pub episodes: Vec<Title>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Show {
    pub title: String,
    pub seasons: Vec<Season>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Shelf {
    /// What someone is in the middle of, or the next episode, latest first.
    pub carry_on: Vec<Title>,
    pub films: Vec<Title>,
    pub shows: Vec<Show>,
}

impl Show {
    fn episodes(&self) -> impl Iterator<Item = &Title> {
        self.seasons.iter().flat_map(|season| &season.episodes)
    }
}

/// How much of it someone has watched, from 0 to 1.
#[uniffi::export]
pub fn watched(item: Media) -> f64 {
    part_watched(&item)
}

#[uniffi::export]
pub fn finished(item: Media) -> bool {
    part_watched(&item) > FINISHED
}

fn part_watched(item: &Media) -> f64 {
    match item.duration {
        Some(duration) if duration > 0.0 => item.position.unwrap_or(0.0) / duration,
        _ => 0.0,
    }
}

/// Such as "Season 1, episode 2", or the year of a film.
#[uniffi::export]
pub fn media_label(item: Media) -> String {
    match (item.season, item.episode, item.year) {
        (Some(season), Some(episode), _) => format!("Season {season}, episode {episode}"),
        (_, _, Some(year)) => year.to_string(),
        _ => String::new(),
    }
}

#[uniffi::export]
pub fn shelve(items: Vec<Media>) -> Shelf {
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut titles: Vec<Title> = Vec::new();
    for item in items {
        let name = item.title.to_lowercase();
        let key = match (item.season, item.episode) {
            (season, Some(episode)) => format!("{name}|s{}e{episode}", season.unwrap_or(0)),
            _ => format!("{name}|{}", item.year.unwrap_or(0)),
        };
        if let Some(&place) = places.get(&key) {
            titles[place].copies.push(item);
        } else {
            places.insert(key.clone(), titles.len());
            titles.push(Title {
                key,
                title: item.title.clone(),
                copies: vec![item],
            });
        }
    }

    let mut films = Vec::new();
    let mut found: HashMap<String, (String, Vec<Title>)> = HashMap::new();
    for mut title in titles {
        title
            .copies
            .sort_by_key(|item| Reverse((item.online, item.watched_at.unwrap_or(0), item.size)));
        if title.copies[0].episode.is_none() {
            films.push(title);
        } else {
            found
                .entry(title.title.to_lowercase())
                .or_insert_with(|| (title.title.clone(), Vec::new()))
                .1
                .push(title);
        }
    }
    films.sort_by_cached_key(|film| film.key.clone());
    let mut shows: Vec<Show> = found
        .into_values()
        .map(|(title, mut episodes)| {
            episodes.sort_by_key(|episode| (episode.copies[0].season, episode.copies[0].episode));
            let mut seasons: Vec<Season> = Vec::new();
            for episode in episodes {
                let number = episode.copies[0].season.unwrap_or(0);
                match seasons.last_mut() {
                    Some(season) if season.number == number => season.episodes.push(episode),
                    _ => seasons.push(Season {
                        number,
                        episodes: vec![episode],
                    }),
                }
            }
            Show { title, seasons }
        })
        .collect();
    shows.sort_by_cached_key(|show| show.title.to_lowercase());
    Shelf {
        carry_on: carry_on(&films, &shows),
        films,
        shows,
    }
}

fn carry_on(films: &[Title], shows: &[Show]) -> Vec<Title> {
    let mut found: Vec<(i64, &Title)> = Vec::new();
    for title in films {
        let item = &title.copies[0];
        let part = part_watched(item);
        if let Some(at) = item.watched_at
            && part > STARTED
            && part <= FINISHED
        {
            found.push((at, title));
        }
    }
    for show in shows {
        let episodes: Vec<&Title> = show.episodes().collect();
        let last = episodes
            .iter()
            .enumerate()
            .filter_map(|(place, episode)| Some((episode.copies[0].watched_at?, place)))
            .max();
        let Some((at, place)) = last else { continue };
        let next = place + usize::from(part_watched(&episodes[place].copies[0]) > FINISHED);
        if let Some(title) = episodes.get(next) {
            found.push((at, title));
        }
    }
    found.sort_by_key(|(at, _)| Reverse(*at));
    found.into_iter().map(|(_, title)| title.clone()).collect()
}

/// What comes after an episode, if there is more of the show.
#[uniffi::export]
pub fn next_episode(items: Vec<Media>, id: i64) -> Option<Media> {
    let shelf = shelve(items);
    shelf.shows.iter().find_map(|show| {
        let mut rest = show
            .episodes()
            .skip_while(|episode| episode.copies.iter().all(|item| item.id != id));
        rest.next()?;
        rest.next().map(|episode| episode.copies[0].clone())
    })
}

/// Whether a title has every word that someone looks for.
#[uniffi::export]
pub fn title_matches(title: String, words: String) -> bool {
    let title = title.to_lowercase();
    words
        .to_lowercase()
        .split_whitespace()
        .all(|word| title.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LibraryKind;

    fn film(id: i64, title: &str) -> Media {
        Media {
            id,
            title: title.to_owned(),
            year: Some(1999),
            season: None,
            episode: None,
            size: 1,
            poster: false,
            kind: LibraryKind::Movies,
            device_id: 1,
            device: "Attic".to_owned(),
            online: true,
            position: None,
            duration: Some(100.0),
            watched_at: None,
        }
    }

    fn episode(id: i64, season: i64, episode: i64) -> Media {
        Media {
            season: Some(season),
            episode: Some(episode),
            year: None,
            kind: LibraryKind::Shows,
            ..film(id, "The Show")
        }
    }

    #[test]
    fn puts_the_best_copy_first() {
        let mut asleep = film(1, "sintel");
        asleep.online = false;
        asleep.size = 9;
        let shelf = shelve(vec![asleep, film(2, "Sintel"), film(3, "Alien")]);
        let titles: Vec<_> = shelf.films.iter().map(|film| film.copies[0].id).collect();
        assert_eq!(titles, [3, 2]);
        assert_eq!(shelf.films[1].copies.len(), 2);
    }

    #[test]
    fn sorts_episodes_and_finds_the_next() {
        let mut seen = episode(5, 1, 10);
        seen.position = Some(99.0);
        seen.watched_at = Some(50);
        let items = vec![episode(6, 2, 1), seen, episode(4, 1, 2)];
        let shelf = shelve(items.clone());
        let show = &shelf.shows[0];
        assert_eq!(show.seasons.len(), 2);
        assert_eq!(show.seasons[0].episodes[1].copies[0].id, 5);
        // The one after the last that was watched to the end.
        assert_eq!(shelf.carry_on[0].copies[0].id, 6);
        assert_eq!(next_episode(items.clone(), 4).unwrap().id, 5);
        assert!(next_episode(items, 6).is_none());
    }

    #[test]
    fn carries_on_with_the_latest() {
        let started = |id, title: &str, at| Media {
            position: Some(50.0),
            watched_at: Some(at),
            ..film(id, title)
        };
        let mut done = started(3, "Done", 9);
        done.position = Some(98.0);
        let shelf = shelve(vec![started(1, "A", 1), started(2, "B", 2), done]);
        let ids: Vec<_> = shelf
            .carry_on
            .iter()
            .map(|title| title.copies[0].id)
            .collect();
        assert_eq!(ids, [2, 1]);
    }

    #[test]
    fn finds_titles() {
        assert!(title_matches("Big Buck Bunny".into(), " bunny BIG ".into()));
        assert!(!title_matches("Big Buck Bunny".into(), "big ben".into()));
        assert_eq!(media_label(episode(1, 2, 3)), "Season 2, episode 3");
        assert_eq!(media_label(film(1, "A")), "1999");
    }
}
