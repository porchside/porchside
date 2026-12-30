import { api, message, query, type Copy, type Device, type Listing } from "./api";
import { join } from "./format";
import { toast } from "./session.svelte";

interface Upload {
  id: number;
  name: string;
  to: string;
  total: number;
  copied: number;
  stage: "waiting" | "running" | "done" | "failed" | "cancelled";
  error: string | null;
  cancel: () => void;
}

export const transfers = $state({ uploads: [] as Upload[], copies: [] as Copy[], open: false });

const AT_ONCE = 2;
const waiting: (() => Promise<void>)[] = [];
let running = 0;
let nextId = 0;

async function work() {
  if (running >= AT_ONCE) return;
  const job = waiting.shift();
  if (!job) return;
  running++;
  await job();
  running--;
  void work();
}

/** Files that were dropped, leaving out folders, which browsers list as well. */
export function droppedFiles(event: DragEvent): File[] {
  const items = [...(event.dataTransfer?.items ?? [])].filter((item) => item.kind === "file");
  const files = items
    .filter((item) => !item.webkitGetAsEntry?.()?.isDirectory)
    .map((item) => item.getAsFile())
    .filter((file) => file !== null);
  if (files.length < items.length) toast("Folders can't be dropped here yet, only files.", true);
  return files;
}

export function upload(device: Device, folder: string, files: File[], done?: () => void) {
  if (!files.length) return;
  transfers.open = true;
  for (const file of files) {
    const request = new XMLHttpRequest();
    transfers.uploads.unshift({
      id: nextId++,
      name: file.name,
      to: device.name,
      total: file.size,
      copied: 0,
      stage: "waiting",
      error: null,
      cancel: () => {},
    });
    // Read it back, because only the copy inside the state updates the screen.
    const item = transfers.uploads[0];
    item.cancel = () => {
      if (item.stage === "waiting" || item.stage === "running") item.stage = "cancelled";
      request.abort();
    };
    waiting.push(
      () =>
        new Promise((finish) => {
          if (item.stage === "cancelled") return finish();
          item.stage = "running";
          request.upload.onprogress = (event) => (item.copied = event.loaded);
          request.onloadend = () => {
            if (item.stage !== "cancelled") {
              const ok = request.status === 201;
              item.stage = ok ? "done" : "failed";
              if (ok) item.copied = item.total;
              else item.error = readError(request);
            }
            done?.();
            finish();
          };
          const path = join(folder, file.name);
          request.open("PUT", `/api/devices/${device.id}/upload?${query({ path })}`);
          request.send(file);
        }),
    );
    void work();
  }
}

function readError(request: XMLHttpRequest): string {
  try {
    return JSON.parse(request.responseText).error;
  } catch {
    return "The upload was interrupted.";
  }
}

/** For files dropped on a device itself: its Downloads folder, if it has one. */
export async function uploadToDevice(device: Device, files: File[]) {
  if (!files.length) return;
  try {
    const start = await api<Listing>("GET", `/devices/${device.id}/files`);
    const downloads = start.entries.find((entry) => entry.folder && entry.name === "Downloads");
    const folder = downloads ? join(start.path, "Downloads") : start.path;
    upload(device, folder, files, () => {});
    toast(`Sending to ${downloads ? "Downloads" : "the home folder"} on ${device.name}`);
  } catch (error) {
    toast(message(error), true);
  }
}

let timer: ReturnType<typeof setTimeout> | undefined;

/** Follows copies between devices until they have all finished. */
export async function watchCopies(done?: () => void) {
  clearTimeout(timer);
  try {
    transfers.copies = await api<Copy[]>("GET", "/copies");
  } catch {
    return;
  }
  if (transfers.copies.some((copy) => copy.stage === "running")) {
    timer = setTimeout(() => void watchCopies(done), 800);
  } else done?.();
}

export async function copy(from: number, paths: string[], to: number, folder: string, done?: () => void) {
  await api("POST", "/copies", { from_device: from, paths, to_device: to, to_folder: folder });
  transfers.open = true;
  void watchCopies(done);
}
