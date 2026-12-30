import type { Media } from "./api";

export interface Title {
  key: string;
  title: string;
  /** The same film can be on several devices. The best one to play is first. */
  copies: Media[];
}
export interface Show {
  title: string;
  episodes: Title[];
}

const better = (a: Media, b: Media) =>
  Number(b.online) - Number(a.online) || (b.watched_at ?? 0) - (a.watched_at ?? 0) || b.size - a.size;

export function gather(items: Media[]): { films: Title[]; shows: Show[] } {
  const titles = new Map<string, Title>();
  for (const item of items) {
    const place = item.episode === null ? item.year : `s${item.season}e${item.episode}`;
    const key = `${item.title.toLowerCase()}|${place}`;
    const known = titles.get(key);
    if (known) known.copies.push(item);
    else titles.set(key, { key, title: item.title, copies: [item] });
  }
  const films: Title[] = [];
  const shows = new Map<string, Show>();
  for (const title of titles.values()) {
    title.copies.sort(better);
    if (title.copies[0].episode === null) {
      films.push(title);
      continue;
    }
    const name = title.title.toLowerCase();
    if (!shows.has(name)) shows.set(name, { title: title.title, episodes: [] });
    shows.get(name)!.episodes.push(title);
  }
  for (const show of shows.values()) {
    show.episodes.sort(({ copies: [a] }, { copies: [b] }) => a.season! - b.season! || a.episode! - b.episode!);
  }
  return { films, shows: [...shows.values()] };
}

export const watched = (item: Media) => (item.duration ? (item.position ?? 0) / item.duration : 0);
export const finished = (item: Media) => watched(item) > 0.93;
export const label = (item: Media) => (item.episode === null ? "" : `Season ${item.season}, episode ${item.episode}`);

/** What someone is in the middle of, or the next episode, latest first. */
export function carryOn(films: Title[], shows: Show[]): Title[] {
  const found: { at: number; title: Title }[] = [];
  for (const title of films) {
    const [item] = title.copies;
    if (item.watched_at && watched(item) > 0.01 && !finished(item)) found.push({ at: item.watched_at, title });
  }
  for (const show of shows) {
    let last = -1;
    show.episodes.forEach((episode, index) => {
      const at = episode.copies[0].watched_at;
      if (at && (last < 0 || at >= show.episodes[last].copies[0].watched_at!)) last = index;
    });
    if (last < 0) continue;
    const next = finished(show.episodes[last].copies[0]) ? show.episodes[last + 1] : show.episodes[last];
    if (next) found.push({ at: show.episodes[last].copies[0].watched_at!, title: next });
  }
  return found.sort((a, b) => b.at - a.at).map((item) => item.title);
}
