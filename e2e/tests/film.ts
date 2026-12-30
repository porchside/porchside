/** Looks at the films from make-videos.sh while they play. */
import type { Page } from "@playwright/test";

const length = 60;

/** The moment that is really on the screen, read from where the white line is, or -1. */
export const moment = (page: Page) =>
  page.locator("video").evaluate((video: HTMLVideoElement, length) => {
    const { videoWidth: width, videoHeight: height } = video;
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = 1;
    const context = canvas.getContext("2d")!;
    context.drawImage(video, 0, height / 2, width, 1, 0, 0, width, 1);
    const { data } = context.getImageData(0, 0, width, 1);
    const bright = [...Array(width).keys()].filter((x) => data[x * 4] + data[x * 4 + 1] + data[x * 4 + 2] > 690);
    if (!bright.length) return -1;
    return ((bright[0] + bright.at(-1)! - 7) / 2 / (width - 8)) * length;
  }, length);

export const subtitle = (page: Page) =>
  page.locator("video").evaluate((video: HTMLVideoElement) => {
    const cue = [...video.textTracks].find((track) => track.mode === "showing")?.activeCues?.[0] as VTTCue | undefined;
    return cue?.text ?? "";
  });

/** What the browser made of the subtitles, for when they don't show. */
export const tracks = (page: Page) =>
  page.locator("track").evaluateAll((all) =>
    all.map((element) => {
      const { track, readyState } = element as HTMLTrackElement;
      return `mode ${track.mode}, state ${readyState}, ${track.cues?.length ?? "no"} cues`;
    }).join("; "),
  );

export const playing = (page: Page) =>
  page.waitForFunction(() => {
    const video = document.querySelector("video")!;
    return !video.paused && video.readyState >= 3 && !video.seeking && video.currentTime > 0;
  }, undefined, { timeout: 40_000 });
