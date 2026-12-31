import { session } from "./session.svelte";

export class ApiError extends Error {
  constructor(
    public status: number,
    message: string,
  ) {
    super(message);
  }
}

type Method = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

export async function api<T = void>(method: Method, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`/api${path}`, {
      method,
      headers: body === undefined ? {} : { "Content-Type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal,
    });
  } catch {
    throw new ApiError(0, "Can't reach Porchside. Check your connection.");
  }
  if (!response.ok) {
    if (response.status === 401 && path !== "/login") session.user = null;
    const problem = await response.json().catch(() => null);
    throw new ApiError(response.status, problem?.error ?? "Something went wrong.");
  }
  const text = await response.text();
  return (text ? JSON.parse(text) : undefined) as T;
}

export const message = (error: unknown) =>
  error instanceof Error ? error.message : "Something went wrong.";

export interface User {
  id: number;
  name: string;
  is_admin: boolean;
}
export interface Access {
  files: "none" | "read" | "write";
  terminal: boolean;
  screen: boolean;
  folder: string;
}
export interface Device {
  id: number;
  name: string;
  host: string;
  port: number;
  username: string;
  os: string;
  icon: string;
  group: string;
  online: boolean;
  access: Access;
}
export interface Entry {
  name: string;
  folder: boolean;
  link: boolean;
  size: number;
  modified: number;
}
export interface Listing {
  path: string;
  parent: string | null;
  writable: boolean;
  entries: Entry[];
}
export interface Library {
  id: number;
  device_id: number;
  device: string;
  path: string;
  name: string;
  kind: "movies" | "shows";
  everyone: boolean;
  scanned_at: number | null;
  items: number;
}
export interface Media {
  id: number;
  title: string;
  year: number | null;
  season: number | null;
  episode: number | null;
  size: number;
  poster: boolean;
  kind: "movies" | "shows";
  device_id: number;
  device: string;
  online: boolean;
  position: number | null;
  duration: number | null;
  watched_at: number | null;
}
export interface Copy {
  id: number;
  name: string;
  from: string;
  to: string;
  total: number;
  copied: number;
  stage: "running" | "done" | "failed" | "cancelled";
  error: string | null;
}
export interface Network {
  enabled: boolean;
  address: string;
  nodes: { name: string; address: string; online: boolean }[];
}

export const query = (values: Record<string, string | number | boolean>) =>
  new URLSearchParams(Object.entries(values).map(([key, value]) => [key, String(value)])).toString();
