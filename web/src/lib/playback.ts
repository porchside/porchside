/** What the server found inside a video. */
export interface Info {
  duration: number | null;
  format: string;
  video: { codec: string; profile: string | null; pixels: string | null; height: number | null } | null;
  audio: { codec: string; channels: number | null; language: string | null; title: string | null }[];
  /** Subtitles inside the file. The index is their number for the server. */
  texts: { index: number; language: string | null; title: string | null; default: boolean; forced: boolean }[];
  /** How many more there are that are pictures, which can't be shown. */
  pictures: number;
}

/** How to play it: as it is, with only the sound converted, or all of it. */
export type Way = "direct" | "copy" | "convert";

const pictures: Record<string, string> = {
  h264: "avc1.640029", hevc: "hvc1.2.4.L153.B0", av1: "av01.0.12M.10", vp9: "vp09.00.50.08", vp8: "vp8",
};
const sounds: Record<string, string> = {
  aac: "mp4a.40.2", mp3: "mp3", opus: "opus", vorbis: "vorbis", flac: "flac", ac3: "ac-3", eac3: "ec-3",
};
const inWebm = ["vp8", "vp9", "av1", "opus", "vorbis"];

/** What the server sends for a video that isn't played as it is. */
export function convertedType(info: Info, way: Way): string {
  const picture = way === "copy" ? pictures[info.video!.codec] : pictures.h264;
  return `video/mp4; codecs="${info.audio.length ? `${picture},${sounds.aac}` : picture}"`;
}

export function choose(info: Info, track: number, can: (type: string) => boolean): Way {
  const video = info.video;
  if (!video) return "direct";
  const sound = info.audio[track];
  // Browsers only play 8-bit h264, although they claim more.
  const odd = video.codec === "h264" && !!video.pixels && !["yuv420p", "yuvj420p"].includes(video.pixels);
  const picture = pictures[video.codec];
  if (!picture || odd) return "convert";

  const webm = inWebm.includes(video.codec) && (!sound || inWebm.includes(sound.codec));
  const container = info.format.includes("mp4") ? "video/mp4" : info.format.includes("webm") && webm ? "video/webm" : "";
  const heard = !sound || (sound.codec in sounds && can(`${container || "video/mp4"}; codecs="${sounds[sound.codec]}"`));
  // Browsers always play the first soundtrack, so others need converting.
  if (container && track === 0 && heard && can(`${container}; codecs="${picture}"`)) return "direct";
  return video.codec !== "vp8" && can(`video/mp4; codecs="${picture}"`) ? "copy" : "convert";
}
