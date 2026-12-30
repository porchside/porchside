/** Something to send: one file, or a folder with everything that is in it. */
export interface Parcel {
  name: string;
  /** Every folder, with the outer ones first. There are none for a single file. */
  folders: string[];
  files: { path: string; file: File }[];
}

const single = (file: File): Parcel => ({ name: file.name, folders: [], files: [{ path: file.name, file }] });

/** What was chosen in a file window. For a folder, that gives the files in it. */
export function chosen(files: File[]): Parcel[] {
  const parcels = files.filter((file) => !file.webkitRelativePath).map(single);
  const inFolders = files.filter((file) => file.webkitRelativePath);
  for (const name of new Set(inFolders.map((file) => file.webkitRelativePath.split("/")[0]))) {
    const own = inFolders
      .map((file) => ({ path: file.webkitRelativePath, file }))
      .filter(({ path }) => path.startsWith(`${name}/`));
    const folders = new Set<string>();
    for (const { path } of own) {
      const parts = path.split("/");
      parts.forEach((_, depth) => depth && folders.add(parts.slice(0, depth).join("/")));
    }
    parcels.push({ name, folders: [...folders], files: own });
  }
  return parcels;
}

/** What was dropped on the page. */
export async function dropped(event: DragEvent): Promise<Parcel[]> {
  const items = [...(event.dataTransfer?.items ?? [])].filter((item) => item.kind === "file");
  // Browsers only tell what it is during the drop, so everything is asked before waiting.
  const found = items.map((item) => ({ entry: item.webkitGetAsEntry?.(), file: item.getAsFile() }));
  const parcels = found.map(({ entry, file }) =>
    entry?.isDirectory ? openFolder(entry as FileSystemDirectoryEntry) : file && single(file),
  );
  return (await Promise.all(parcels)).filter((parcel) => parcel !== null);
}

async function openFolder(top: FileSystemDirectoryEntry): Promise<Parcel> {
  const parcel: Parcel = { name: top.name, folders: [top.name], files: [] };
  const waiting = [{ folder: top, path: top.name }];
  // Grows while it goes on.
  for (const { folder, path } of waiting) {
    for (const entry of await list(folder)) {
      const at = `${path}/${entry.name}`;
      if (entry.isDirectory) {
        parcel.folders.push(at);
        waiting.push({ folder: entry as FileSystemDirectoryEntry, path: at });
      } else {
        const file = await new Promise<File>((found, failed) => (entry as FileSystemFileEntry).file(found, failed));
        parcel.files.push({ path: at, file });
      }
    }
  }
  return parcel;
}

/** Browsers give a folder in parts of a hundred, and then an empty one. */
async function list(folder: FileSystemDirectoryEntry): Promise<FileSystemEntry[]> {
  const reader = folder.createReader();
  const all: FileSystemEntry[] = [];
  for (;;) {
    const part = await new Promise<FileSystemEntry[]>((found, failed) => reader.readEntries(found, failed));
    if (!part.length) return all;
    all.push(...part);
  }
}
