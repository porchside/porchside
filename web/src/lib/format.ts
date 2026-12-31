export function size(bytes: number): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let unit = 0;
  while (bytes >= 1000 && unit < units.length - 1) {
    bytes /= 1000;
    unit++;
  }
  return `${bytes >= 100 || unit === 0 ? Math.round(bytes) : bytes.toFixed(1)} ${units[unit]}`;
}

export function clock(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds || 0));
  const minutes = Math.floor(total / 60) % 60;
  const hours = Math.floor(total / 3600);
  const rest = String(total % 60).padStart(2, "0");
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

const dates = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
export const date = (seconds: number) => (seconds ? dates.format(seconds * 1000) : "");

export const systems: Record<string, string> = { macos: "Mac", windows: "Windows", linux: "Linux" };

export const join = (folder: string, name: string) => `${folder.replace(/\/+$/, "")}/${name}`;
export const nameOf = (path: string) => path.replace(/\/+$/, "").split("/").pop() || "/";

type Kind = "folder" | "image" | "video" | "audio" | "text" | "archive" | "other";
const kinds: [Kind, string][] = [
  ["image", "jpg jpeg png gif webp avif bmp heic"],
  ["video", "mp4 mkv webm mov avi m4v ts wmv mpg mpeg"],
  ["audio", "mp3 flac m4a aac ogg opus wav"],
  ["text", "txt md log json yaml yml toml ini conf cfg csv srt vtt xml html css js ts py rs go sh ps1 c h cpp java sql env"],
  ["archive", "zip tar gz tgz xz 7z rar bz2 zst dmg iso"],
];

export function kindOf(name: string, folder = false): Kind {
  if (folder) return "folder";
  const extension = name.includes(".") ? name.split(".").pop()!.toLowerCase() : "";
  return kinds.find(([, list]) => list.split(" ").includes(extension))?.[0] ?? "other";
}

/** How to find this browser in a list of them later. */
export function thisBrowser(): string {
  const { userAgent, maxTouchPoints } = navigator;
  const find = (all: string) => all.split(" ").map((one) => one.split("=")).find(([sign]) => userAgent.includes(sign));
  const [, browser] = find("Edg=Edge OPR=Opera Firefox=Firefox FxiOS=Firefox CriOS=Chrome Chrome=Chrome Safari=Safari") ?? ["", "Browser"];
  const [, system] = find("iPhone=iPhone iPad=iPad Android=Android Mac=Mac Windows=Windows CrOS=ChromeOS Linux=Linux") ?? ["", "something"];
  // Tablets from Apple say that they are a Mac.
  return `${browser} on ${system === "Mac" && maxTouchPoints > 1 ? "iPad" : system}`;
}
