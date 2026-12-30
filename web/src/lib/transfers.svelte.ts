import { ApiError, api, message, query, type Copy, type Device, type Listing } from "./api";
import { join } from "./format";
import type { Parcel } from "./parcels";
import { toast } from "./session.svelte";

interface Upload {
  id: number;
  name: string;
  to: string;
  total: number;
  copied: number;
  stage: "waiting" | "running" | "done" | "failed" | "cancelled";
  error: string | null;
  /** Something to know about it, although it worked. */
  note: string;
  cancel: () => void;
}

export const transfers = $state({ uploads: [] as Upload[], copies: [] as Copy[], open: false });

const AT_ONCE = 2;
/** Small files spend most of their time waiting for an answer. */
const FILES_AT_ONCE = 4;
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

export function upload(device: Device, folder: string, parcels: Parcel[], done?: () => void) {
  if (!parcels.length) return;
  transfers.open = true;
  for (const parcel of parcels) {
    const stop = new AbortController();
    transfers.uploads.unshift({
      id: nextId++,
      name: parcel.name,
      to: device.name,
      total: parcel.files.reduce((sum, { file }) => sum + file.size, 0),
      copied: 0,
      stage: "waiting",
      error: null,
      note: "",
      cancel: () => {},
    });
    // Read it back, because only the copy inside the state updates the screen.
    const item = transfers.uploads[0];
    item.cancel = () => {
      if (item.stage === "waiting" || item.stage === "running") item.stage = "cancelled";
      stop.abort();
    };
    waiting.push(async () => {
      if (item.stage === "cancelled") return;
      item.stage = "running";
      const problem = await send(device, folder, parcel, item, stop);
      // It can have been cancelled in the meantime.
      if (item.stage === "running") {
        item.stage = problem ? "failed" : "done";
        item.error = problem || null;
        if (!problem) item.copied = item.total;
      }
      done?.();
    });
    void work();
  }
}

/** Sends everything in a parcel, and returns what went wrong. */
async function send(device: Device, to: string, parcel: Parcel, item: Upload, stop: AbortController): Promise<string> {
  const isFolder = parcel.folders.length > 0;
  for (const folder of parcel.folders) {
    if (stop.signal.aborted) return "";
    try {
      await api("POST", `/devices/${device.id}/folder`, { path: join(to, folder) });
    } catch (error) {
      // What is missing in a folder that is already there gets added to it.
      if (!(error instanceof ApiError && error.status === 409)) return message(error);
    }
  }

  let finished = 0;
  let alreadyThere = 0;
  let lost = "";
  const refused: string[] = [];
  const underWay = new Map<File, number>();
  const show = () => (item.copied = [...underWay.values()].reduce((sum, sent) => sum + sent, finished));
  const left = parcel.files.values();
  async function sendFiles() {
    for (const { path, file } of left) {
      if (stop.signal.aborted) return;
      const { status, error } = await put(device, join(to, path), file, stop.signal, (sent) => {
        underWay.set(file, sent);
        show();
      });
      underWay.delete(file);
      if (stop.signal.aborted) return;
      finished += file.size;
      show();
      if (status === 201) continue;
      if (isFolder && status === 409) alreadyThere++;
      // A name the device doesn't allow, for example. The others can still be sent.
      else if (isFolder && status >= 400 && status < 500 && status !== 401) refused.push(`${path}: ${error}`);
      else {
        lost ||= error;
        stop.abort();
      }
    }
  }
  await Promise.all(Array.from({ length: FILES_AT_ONCE }, sendFiles));
  if (alreadyThere) item.note = alreadyThere === 1 ? "Done, 1 file was already there" : `Done, ${alreadyThere} files were already there`;
  if (lost || !refused.length) return lost;
  return refused.length === 1 ? refused[0] : `${refused.length} files weren't sent, such as ${refused[0]}`;
}

function put(device: Device, path: string, file: File, stop: AbortSignal, progress: (sent: number) => void) {
  return new Promise<{ status: number; error: string }>((finish) => {
    const request = new XMLHttpRequest();
    const abort = () => request.abort();
    stop.addEventListener("abort", abort);
    request.upload.onprogress = (event) => progress(event.loaded);
    request.onloadend = () => {
      stop.removeEventListener("abort", abort);
      finish({ status: request.status, error: readError(request) });
    };
    request.open("PUT", `/api/devices/${device.id}/upload?${query({ path })}`);
    request.send(file);
  });
}

function readError(request: XMLHttpRequest): string {
  try {
    return JSON.parse(request.responseText).error;
  } catch {
    return "The upload was interrupted.";
  }
}

/** For what is dropped on a device itself: its Downloads folder, if it has one. */
export async function uploadToDevice(device: Device, parcels: Parcel[]) {
  if (!parcels.length) return;
  try {
    const start = await api<Listing>("GET", `/devices/${device.id}/files`);
    const downloads = start.entries.find((entry) => entry.folder && entry.name === "Downloads");
    const folder = downloads ? join(start.path, "Downloads") : start.path;
    upload(device, folder, parcels, () => {});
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
